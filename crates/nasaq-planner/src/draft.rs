//! Turns the role's `mimar_plan` answer into a [`Plan`]: WBS codes (Asas is pillar 0, the rest
//! count from 1), brick keys replaced by codes in `depends_on` and the cycles, sources completed
//! from the intake index. What can't be turned into the plan comes back as problems for the
//! model, next to the validator's findings.

use std::collections::BTreeMap;

use nasaq_mimar::*;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Review minutes a cycle holds when the planner doesn't say: 2 reviewers × 90 min × 10 days
/// (mimar.md §5).
pub const DEFAULT_CAPACITY_MIN: u32 = 1800;

/// What the conversion needs from outside the answer.
pub struct Ctx<'a> {
    pub request: &'a str,
    pub mode: &'a str,
    /// Source id → path, from the intake index.
    pub sources: &'a BTreeMap<String, String>,
    /// Source id → digest, for sources the model uses but didn't list.
    pub digests: &'a BTreeMap<String, String>,
    /// Whether the plan must have Asas (pillar 0).
    pub asas: Asas,
}

/// What the plan must do about Asas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asas {
    /// The project has no foundation: pillar 0 is required.
    Required,
    /// The foundation exists: no Asas work.
    Forbidden,
    /// Either (a foundation change in a project that has one).
    Allowed,
}

/// The plan and the problems found while building it.
pub struct Built {
    pub plan: Plan,
    pub problems: Vec<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(|s| s.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn text(v: &Value) -> String {
    v.as_str().map(str::trim).unwrap_or_default().to_string()
}

fn typed<T: DeserializeOwned>(v: &Value) -> Option<T> {
    serde_json::from_value(v.clone()).ok()
}

/// Builds the plan from `draft`.
pub fn build(draft: &Value, cx: &Ctx<'_>) -> Built {
    let mut problems = Vec::new();
    let mut plan = Plan::empty(1, cx.request, cx.mode);
    let p = &mut plan.project;
    p.title = text(&draft["title"]);
    p.vision = text(&draft["vision"]);
    p.outcomes = draft["outcomes"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|o| Outcome { id: text(&o["id"]), text: text(&o["text"]), metric: text(&o["metric"]) })
                .collect()
        })
        .unwrap_or_default();
    p.constraints = strings(&draft["constraints"]);
    p.non_goals = strings(&draft["non_goals"]);
    p.assumptions = strings(&draft["assumptions"]);
    p.open_questions = strings(&draft["open_questions"]);
    p.risks = draft["risks"]
        .as_array()
        .map(|a| a.iter().map(|r| ProjectRisk { text: text(&r["text"]), mitigation: text(&r["mitigation"]) }).collect())
        .unwrap_or_default();
    for s in draft["sources"].as_array().into_iter().flatten() {
        let id = text(&s["id"]).to_uppercase();
        if id.is_empty() || p.sources.iter().any(|x| x.id == id) {
            continue;
        }
        // Only the request's sources (SRCn) are sources; files and the request itself aren't.
        if let Some(path) = cx.sources.get(&id) {
            p.sources.push(SourceRef { id, path: path.clone(), gives: text(&s["gives"]) });
        }
    }

    // Codes: Asas first as 0, then the others from 1 in order.
    let pillars: Vec<&Value> = draft["pillars"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let asas_count = pillars.iter().filter(|p| p["asas"].as_bool() == Some(true)).count();
    if asas_count > 1 {
        problems.push("only one pillar can be Asas (asas: true)".into());
    }
    match (cx.asas, asas_count) {
        (Asas::Required, 0) => problems.push(
            "the project has no foundation yet: add the Asas pillar (asas: true) with the foundation bricks".into(),
        ),
        (Asas::Forbidden, n) if n > 0 => {
            problems.push("the project already has its foundation: leave out the Asas pillar".into())
        }
        _ => {}
    }
    let mut keys: BTreeMap<String, String> = BTreeMap::new(); // key → code
    let mut deps: Vec<(String, Vec<String>)> = Vec::new(); // code → raw depends_on
    let mut tree = Vec::new();
    let mut next = 1;
    let mut asas_done = false;
    let only_pillar = pillars.iter().filter(|p| p["asas"].as_bool() != Some(true)).count() == 1;
    for pv in pillars {
        let is_asas = pv["asas"].as_bool() == Some(true) && !asas_done;
        let code = if is_asas {
            asas_done = true;
            "0".to_string()
        } else {
            next += 1;
            (next - 1).to_string()
        };
        let mut pillar = Node::new(&code, NodeType::Pillar, &text(&pv["title"]));
        pillar.asas = is_asas;
        pillar.description = text(&pv["description"]);
        pillar.outcomes = if is_asas { Vec::new() } else { strings(&pv["outcomes"]) };
        // A pillar that names no outcome, when it is the only one or there is only one outcome,
        // can only mean all of them.
        if !is_asas && pillar.outcomes.is_empty() && (plan.project.outcomes.len() == 1 || only_pillar) {
            pillar.outcomes = plan.project.outcomes.iter().map(|o| o.id.clone()).collect();
        }
        for (fi, fv) in pv["features"].as_array().into_iter().flatten().enumerate() {
            let fcode = format!("{code}.{}", fi + 1);
            let mut f = Node::new(&fcode, NodeType::Feature, &text(&fv["title"]));
            f.priority = typed(&fv["priority"]);
            f.value = text(&fv["value"]);
            f.rolling_wave = fv["rolling_wave"].as_bool() == Some(true);
            f.deferred = text(&fv["deferred"]);
            for (si, sv) in fv["stories"].as_array().into_iter().flatten().enumerate() {
                let scode = format!("{fcode}.{}", si + 1);
                let mut s = Node::new(&scode, NodeType::Story, &text(&sv["title"]));
                s.statement = text(&sv["statement"]);
                s.acceptance =
                    strings(&sv["acceptance"]).into_iter().map(|t| Acceptance { text: t, check: None }).collect();
                s.rolling_wave = sv["rolling_wave"].as_bool() == Some(true);
                s.deferred = text(&sv["deferred"]);
                for (bi, bv) in sv["bricks"].as_array().into_iter().flatten().enumerate() {
                    let bcode = format!("{scode}.{}", bi + 1);
                    let key = text(&bv["key"]);
                    if !key.is_empty() && keys.insert(key.clone(), bcode.clone()).is_some() {
                        problems.push(format!("brick key `{key}` is used twice; keys must be unique"));
                    }
                    let b = brick(&bcode, bv, cx.sources);
                    deps.push((bcode, strings(&bv["depends_on"])));
                    s.children.push(b);
                }
                f.children.push(s);
            }
            pillar.children.push(f);
        }
        tree.push(pillar);
    }
    // Asas sorts first.
    tree.sort_by_key(|p| p.id.parse::<u64>().unwrap_or(u64::MAX));
    plan.tree = tree;

    // depends_on: keys → codes; Asas is implicit for everything outside it.
    let resolve = |d: &str| keys.get(d).cloned().unwrap_or_else(|| d.to_string());
    for (code, raw) in deps {
        let mut out: Vec<String> = Vec::new();
        for d in raw {
            let c = resolve(&d);
            if !code.starts_with("0.") && c.starts_with("0.") {
                continue;
            }
            if !keys.contains_key(&d) && !keys.values().any(|v| v == &d) {
                problems.push(format!("brick {code} depends on `{d}`, which is no brick key in the plan"));
            }
            if !out.contains(&c) {
                out.push(c);
            }
        }
        if let Some(n) = plan.find_mut(&code) {
            n.depends_on = out;
        }
    }

    // Sources used by bricks but not listed get listed with their digest.
    let used: Vec<String> =
        plan.bricks().iter().flat_map(|b| b.context.iter().flat_map(|c| c.sources.clone())).collect();
    for id in used {
        if !plan.project.sources.iter().any(|s| s.id == id)
            && let Some(path) = cx.sources.get(&id)
        {
            let gives = cx.digests.get(&id).cloned().unwrap_or_default();
            plan.project.sources.push(SourceRef { id, path: path.clone(), gives });
        }
    }

    // Cycles.
    for (i, cv) in draft["cycles"].as_array().into_iter().flatten().enumerate() {
        let bricks: Vec<String> = strings(&cv["bricks"]).iter().map(|b| resolve(b)).collect();
        plan.cycles.push(Cycle {
            id: format!("C{}", i + 1),
            goal: text(&cv["goal"]),
            review_capacity_min: DEFAULT_CAPACITY_MIN,
            bricks,
        });
    }
    if plan.cycles.is_empty() && !plan.bricks().is_empty() {
        let bricks = plan.bricks().iter().map(|b| b.id.clone()).collect();
        let goal = format!("Deliver {}", plan.project.title);
        plan.cycles.push(Cycle { id: "C1".into(), goal, review_capacity_min: DEFAULT_CAPACITY_MIN, bricks });
    }
    Built { plan, problems }
}

fn brick(code: &str, v: &Value, cx_sources: &BTreeMap<String, String>) -> Node {
    let mut b = Node::new(code, NodeType::Brick, &text(&v["title"]));
    b.kind = typed(&v["kind"]);
    b.deliverable = text(&v["deliverable"]);
    b.acceptance = v["acceptance"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| match x {
                    Value::String(s) => Acceptance { text: s.trim().to_string(), check: None },
                    _ => {
                        Acceptance { text: text(&x["text"]), check: Some(text(&x["check"])).filter(|c| !c.is_empty()) }
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let c = &v["context"];
    // A brick's sources are the request's SRCn; anything else it named is a file to read.
    let (mut sources, mut files) = (Vec::new(), strings(&c["files"]));
    for s in strings(&c["sources"]) {
        let id = s.to_uppercase();
        if cx_sources.contains_key(&id) {
            sources.push(id);
        } else if (s.contains('/') || s.contains('.')) && !files.contains(&s) {
            files.push(s);
        }
    }
    let context = Context { files, sources, contracts: strings(&c["contracts"]), notes: text(&c["notes"]) };
    b.context = Some(context);
    b.touches = strings(&v["touches"]);
    let needs = strings(&v["needs"]);
    let role = Some(text(&v["suggested_role"])).filter(|r| !r.is_empty());
    if !needs.is_empty() || role.is_some() {
        b.hints = Some(Hints { needs, suggested_role: role });
    }
    b.risk = typed(&v["risk"]);
    b.human_gate = match &v["human_gate"] {
        Value::Array(a) => {
            let mut g: Vec<Gate> = a.iter().filter_map(typed).collect();
            if g.len() > 1 {
                g.retain(|x| *x != Gate::None);
            }
            g.dedup();
            (!g.is_empty()).then_some(Gates(g))
        }
        other => typed(other),
    };
    b.estimate = typed(&v["estimate"]);
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub(crate) fn brick_json(key: &str, deps: &[&str]) -> Value {
        json!({
            "key": key, "title": format!("Login rate limit {key}"), "kind": "code",
            "deliverable": "Middleware with 429", "acceptance": [{ "text": "6th try gets 429", "check": "cargo test" }],
            "context": { "files": ["src/auth.rs"], "sources": ["src1"] }, "touches": [format!("src/{key}.rs")],
            "depends_on": deps, "risk": "medium", "human_gate": ["review"],
            "estimate": { "ai_turns": 20, "review_min": 15, "human_hours": 0, "confidence": "high" }
        })
    }

    #[test]
    fn codes_keys_asas_and_sources() {
        let draft = json!({
            "title": "Auth", "vision": "Safe logins", "outcomes": [{ "id": "O1", "text": "No brute force", "metric": "0" }],
            "pillars": [
                { "title": "Auth", "outcomes": ["O1"], "features": [{ "title": "Limits", "priority": "must", "value": "v",
                    "stories": [{ "title": "Limit", "statement": "As a user…", "acceptance": ["Given…"],
                        "bricks": [brick_json("b1", &[]), brick_json("b2", &["b1", "a1"])] }] }] },
                { "asas": true, "title": "Asas", "features": [{ "title": "Rules", "priority": "must", "value": "v",
                    "stories": [{ "title": "Rules", "statement": "To enable…", "acceptance": ["Given…"],
                        "bricks": [brick_json("a1", &[])] }] }] }
            ]
        });
        let sources = BTreeMap::from([("SRC1".to_string(), "docs/spec.md".to_string())]);
        let digests = BTreeMap::from([("SRC1".to_string(), "the spec".to_string())]);
        let cx = Ctx { request: "REQ-0001", mode: "mujaz", sources: &sources, digests: &digests, asas: Asas::Required };
        let built = build(&draft, &cx);
        assert!(built.problems.is_empty(), "{:?}", built.problems);
        let p = built.plan;
        assert_eq!(p.tree[0].id, "0");
        assert!(p.tree[0].asas);
        assert_eq!(p.tree[1].id, "1");
        assert_eq!(p.find("1.1.1.2").unwrap().depends_on, ["1.1.1.1"], "Asas is implicit");
        assert_eq!(p.project.sources[0].path, "docs/spec.md");
        assert_eq!(p.cycles[0].bricks.len(), 3);

        let cx = Ctx { asas: Asas::Forbidden, ..cx };
        let built = build(&draft, &cx);
        assert!(built.problems.iter().any(|p| p.contains("leave out the Asas")), "{:?}", built.problems);
    }

    #[test]
    fn unknown_keys_and_missing_asas_are_problems() {
        let draft = json!({ "title": "T", "vision": "V", "outcomes": [], "pillars": [
            { "title": "P", "outcomes": [], "features": [{ "title": "F", "priority": "must", "value": "v",
                "stories": [{ "title": "S", "statement": "s", "acceptance": [], "bricks": [brick_json("b1", &["nope"])] }] }] }
        ] });
        let none = BTreeMap::new();
        let cx = Ctx { request: "REQ-0001", mode: "lamha", sources: &none, digests: &none, asas: Asas::Required };
        let built = build(&draft, &cx);
        let all = built.problems.join(" | ");
        assert!(all.contains("`nope`") && all.contains("no foundation"), "{all}");
    }

    #[test]
    fn files_named_as_sources_become_files_and_a_lone_outcome_is_linked() {
        let mut b = brick_json("b1", &[]);
        b["context"]["sources"] = json!(["src1", "REQ-0001", "shop/store.py"]);
        let draft = json!({ "title": "T", "vision": "V", "outcomes": [{ "id": "O1", "text": "t", "metric": "m" }],
            "sources": [{ "id": "SRC1", "gives": "g" }, { "id": "shop/store.py", "gives": "code" }, { "id": "REQ-0001" }],
            "pillars": [{ "title": "P", "features": [{ "title": "F", "priority": "must", "value": "v",
                "stories": [{ "title": "S", "statement": "s", "acceptance": [], "bricks": [b] }] }] }] });
        let sources = BTreeMap::from([("SRC1".to_string(), "docs/spec.md".to_string())]);
        let cx =
            Ctx { request: "REQ-0001", mode: "lamha", sources: &sources, digests: &sources, asas: Asas::Forbidden };
        let p = build(&draft, &cx).plan;
        assert_eq!(p.project.sources.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["SRC1"]);
        let ctx = p.find("1.1.1.1").unwrap().context.clone().unwrap();
        assert_eq!(ctx.sources, ["SRC1"]);
        assert!(ctx.files.contains(&"shop/store.py".to_string()), "{:?}", ctx.files);
        assert_eq!(p.tree[0].outcomes, ["O1"]);

        let mut two = draft.clone();
        two["outcomes"] =
            json!([{ "id": "O1", "text": "t", "metric": "m" }, { "id": "O2", "text": "u", "metric": "n" }]);
        assert_eq!(build(&two, &cx).plan.tree[0].outcomes, ["O1", "O2"], "the only pillar links them all");
    }
}
