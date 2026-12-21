//! Which model a role uses (pipeline.md §15.1). A binding is a specific model
//! (`provider:model`) or a route (`route:smart`); routes map to models per user. Bindings come
//! from, in order: the request, the project, the global config, then the role's default. A model
//! that can't be reached with the user's keys is skipped along the role's fallback list, and the
//! reason is kept, so nothing switches silently.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A model choice: a specific model, or a route resolved through [`Bindings::routes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Binding {
    Model { provider: String, model: String },
    Route(String),
}

impl Binding {
    /// Parses `provider:model` or `route:<name>`. The model part may itself contain colons
    /// (`ollama:qwen3:8b`).
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let (head, rest) =
            text.split_once(':').ok_or_else(|| format!("`{text}`: use provider:model or route:<name>"))?;
        if head.is_empty() || rest.is_empty() {
            return Err(format!("`{text}`: use provider:model or route:<name>"));
        }
        Ok(if head == "route" {
            Self::Route(rest.to_string())
        } else {
            Self::Model { provider: head.to_string(), model: rest.to_string() }
        })
    }
}

impl std::fmt::Display for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Model { provider, model } => write!(f, "{provider}:{model}"),
            Self::Route(r) => write!(f, "route:{r}"),
        }
    }
}

impl TryFrom<String> for Binding {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Self::parse(&s)
    }
}

impl From<Binding> for String {
    fn from(b: Binding) -> String {
        b.to_string()
    }
}

/// Models Al-Muwazzi may give to bricks: `provider:pattern` globs, `*` matching any run of
/// characters (`anthropic:*`, `openrouter:deepseek/*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pool {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny: Vec<String>,
}

impl Pool {
    /// Whether `provider:model` may be used for bricks. An empty allow list allows everything.
    pub fn allows(&self, provider: &str, model: &str) -> bool {
        let id = format!("{provider}:{model}");
        let hit = |pats: &[String]| pats.iter().any(|p| glob(p, &id));
        (self.allow.is_empty() || hit(&self.allow)) && !hit(&self.deny)
    }
}

/// `*` matches any run of characters (including none); everything else matches itself.
pub fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || text.len() < first.len() + last.len() || !text.ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// One layer of settings: `[roles]`, `[routes]` and `[pool]` from the global config or a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bindings {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, Binding>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub routes: BTreeMap<String, Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool: Option<Pool>,
    /// How routes left unset are filled from the connected models (`quality` when unset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_strategy: Option<crate::auto::Strategy>,
}

impl Bindings {
    /// True when nothing is set.
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.routes.is_empty() && self.pool.is_none() && self.route_strategy.is_none()
    }
}

/// Where a role's model choice came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Request,
    Project,
    Global,
    /// The role's own default (a route, usually).
    Default,
    /// Nothing else was reachable: the connected default provider and model.
    Fallback,
}

/// The settings in force, narrowest first: the request, the project, the global config.
#[derive(Debug, Clone, Default)]
pub struct Layers {
    pub request: Bindings,
    pub project: Bindings,
    pub global: Bindings,
    /// Routes no layer sets, filled from the connected models (see [`crate::auto::fill`]).
    pub auto: BTreeMap<String, crate::auto::AutoRoute>,
}

/// The model a role will use, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolved {
    pub provider: String,
    pub model: String,
    /// The binding that was chosen, as written (`route:smart`, `anthropic:…`).
    pub binding: String,
    pub source: Source,
    /// The route the model came through, if any.
    pub route: Option<String>,
    /// Choices skipped on the way, each with its reason ("anthropic isn't connected").
    pub skipped: Vec<String>,
}

/// Why a binding can't be resolved.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    #[error("no model for role `{role}`: {}", .tried.join("; "))]
    Nothing { role: String, tried: Vec<String> },
}

impl Layers {
    /// The binding for `role` and where it's set, or `None` when only the default applies.
    pub fn role(&self, role: &str) -> Option<(Binding, Source)> {
        [(&self.request, Source::Request), (&self.project, Source::Project), (&self.global, Source::Global)]
            .into_iter()
            .find_map(|(b, s)| b.roles.get(role).map(|x| (x.clone(), s)))
    }

    /// The model `route` stands for, narrowest layer first, then the filled-in one.
    pub fn route(&self, route: &str) -> Option<Binding> {
        self.set_route(route).or_else(|| self.auto.get(route).and_then(|a| Binding::parse(&a.binding).ok()))
    }

    /// The model a layer sets for `route`, narrowest first (not the filled-in one).
    pub fn set_route(&self, route: &str) -> Option<Binding> {
        [&self.request, &self.project, &self.global].into_iter().find_map(|b| b.routes.get(route).cloned())
    }

    /// Every route a layer sets, as `name → provider:model`.
    pub fn set_routes(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for b in [&self.global, &self.project, &self.request] {
            out.extend(b.routes.iter().map(|(k, v)| (k.clone(), v.to_string())));
        }
        out
    }

    /// The route strategy in force (the narrowest layer that sets one).
    pub fn strategy(&self) -> crate::auto::Strategy {
        [&self.request, &self.project, &self.global].into_iter().find_map(|b| b.route_strategy).unwrap_or_default()
    }

    /// The pool in force (the narrowest layer that sets one).
    pub fn pool(&self) -> Pool {
        [&self.request, &self.project, &self.global].into_iter().find_map(|b| b.pool.clone()).unwrap_or_default()
    }

    /// Resolves `role`: its binding (or `default`), then each of `fallback`, then
    /// `last_resort` (the connected default provider and model). `reachable(provider, model)`
    /// says why a model can't be used, or `None` when it can.
    pub fn resolve(
        &self,
        role: &str,
        default: &Binding,
        fallback: &[Binding],
        last_resort: Option<(String, String)>,
        reachable: impl Fn(&str, &str) -> Option<String>,
    ) -> Result<Resolved, ResolveError> {
        let (first, source) = self.role(role).unwrap_or((default.clone(), Source::Default));
        let mut tried = Vec::new();
        let candidates = std::iter::once((first, source))
            .chain(fallback.iter().map(|b| (b.clone(), Source::Default)))
            .chain(last_resort.map(|(provider, model)| (Binding::Model { provider, model }, Source::Fallback)));
        for (binding, source) in candidates {
            let (target, route) = match &binding {
                Binding::Model { .. } => (Some(binding.clone()), None),
                Binding::Route(r) => (self.route(r), Some(r.clone())),
            };
            match target {
                Some(Binding::Model { provider, model }) => match reachable(&provider, &model) {
                    None => {
                        return Ok(Resolved {
                            provider,
                            model,
                            binding: binding.to_string(),
                            source,
                            route,
                            skipped: tried,
                        });
                    }
                    Some(why) => tried.push(format!("{binding}: {why}")),
                },
                Some(Binding::Route(r)) => tried.push(format!("{binding}: route points at another route (route:{r})")),
                None => tried
                    .push(format!("{binding}: the route isn't set (`nasaq route set {}`)", route.unwrap_or_default())),
            }
        }
        Err(ResolveError::Nothing { role: role.to_string(), tried })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> Binding {
        Binding::parse(s).unwrap()
    }

    #[test]
    fn bindings_parse_and_print() {
        assert_eq!(
            b("anthropic:claude-opus-5-5"),
            Binding::Model { provider: "anthropic".into(), model: "claude-opus-5-5".into() }
        );
        assert_eq!(b("ollama:qwen3:8b").to_string(), "ollama:qwen3:8b");
        assert_eq!(b("route:smart"), Binding::Route("smart".into()));
        assert!(Binding::parse("opus").is_err());
        assert!(Binding::parse(":x").is_err());
        let json = serde_json::to_string(&b("route:fast")).unwrap();
        assert_eq!(json, "\"route:fast\"");
    }

    #[test]
    fn globs_and_the_pool() {
        assert!(glob("anthropic:*", "anthropic:claude-opus-5-5"));
        assert!(glob("openrouter:deepseek/*", "openrouter:deepseek/v4"));
        assert!(glob("openrouter:*:free", "openrouter:meta/llama:free"));
        assert!(!glob("openrouter:*:free", "openrouter:meta/llama"));
        assert!(glob("a*b*c", "aXXbYYc") && !glob("a*b*c", "aXXcYYb"));
        let pool =
            Pool { allow: vec!["anthropic:*".into(), "openrouter:*".into()], deny: vec!["openrouter:*:free".into()] };
        assert!(pool.allows("anthropic", "claude-haiku-5-5"));
        assert!(!pool.allows("openrouter", "x:free"));
        assert!(!pool.allows("groq", "llama"));
        assert!(Pool::default().allows("anything", "at-all"));
    }

    #[test]
    fn the_narrowest_setting_wins_and_routes_resolve() {
        let mut layers = Layers::default();
        layers.global.roles.insert("muwazzi".into(), b("route:balanced"));
        layers.global.routes.insert("balanced".into(), b("anthropic:claude-sonnet-5-5"));
        layers.global.routes.insert("smart".into(), b("anthropic:claude-opus-5-5"));
        let ok = |_: &str, _: &str| None;

        let r = layers.resolve("muwazzi", &b("route:smart"), &[], None, ok).unwrap();
        assert_eq!(
            (r.model.as_str(), r.source, r.route.as_deref()),
            ("claude-sonnet-5-5", Source::Global, Some("balanced"))
        );

        layers.project.roles.insert("muwazzi".into(), b("anthropic:claude-opus-5-5"));
        let r = layers.resolve("muwazzi", &b("route:smart"), &[], None, ok).unwrap();
        assert_eq!((r.model.as_str(), r.source), ("claude-opus-5-5", Source::Project));

        layers.request.roles.insert("muwazzi".into(), b("groq:llama-4"));
        assert_eq!(layers.resolve("muwazzi", &b("route:smart"), &[], None, ok).unwrap().source, Source::Request);

        let r = layers.resolve("mukhattit", &b("route:smart"), &[], None, ok).unwrap();
        assert_eq!((r.model.as_str(), r.source), ("claude-opus-5-5", Source::Default));
    }

    #[test]
    fn unreachable_models_fall_back_and_say_why() {
        let mut layers = Layers::default();
        layers.global.roles.insert("muassis".into(), b("openai:gpt-5"));
        let only_anthropic =
            |p: &str, _: &str| if p == "anthropic" { None } else { Some(format!("{p} isn't connected")) };
        let r = layers
            .resolve(
                "muassis",
                &b("route:balanced"),
                &[b("route:fast")],
                Some(("anthropic".into(), "claude-sonnet-5-5".into())),
                only_anthropic,
            )
            .unwrap();
        assert_eq!((r.provider.as_str(), r.source), ("anthropic", Source::Fallback));
        assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
        assert!(r.skipped[0].contains("openai isn't connected"));
        assert!(r.skipped[1].contains("route isn't set"));

        let err = layers.resolve("muassis", &b("route:balanced"), &[], None, only_anthropic).unwrap_err();
        assert!(err.to_string().contains("no model for role `muassis`"));
    }
}
