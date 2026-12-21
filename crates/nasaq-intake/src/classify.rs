//! Classification (pipeline.md §5.2 step 6, §6.2, §9.2): size, risk and type from the request's
//! words and its sources, by fixed rules in English and Arabic, and the planning mode when the
//! submitter left it on `auto`. Deterministic, so the same request always gets the same answer,
//! and every choice says why.

use crate::model::{CLASSIFICATION_SCHEMA, ChangeType, Classification, PlanningMode, Risk, Size, SourceRecord};
use crate::search::normalize;

/// What classification looks at besides the text.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    pub sources: &'a [SourceRecord],
    /// The project has no files yet besides `.nasaq/` (and the attachments).
    pub empty_project: bool,
}

/// Words (normalised, lowercase) that make a request smaller or larger.
const SMALL: &[&str] = &[
    "typo",
    "rename",
    "tweak",
    "small",
    "minor",
    "one line",
    "one-line",
    "wording",
    "label",
    "color of",
    "colour of",
    "خطا املائي",
    "تعديل بسيط",
    "اعاده تسميه",
    "صغير",
];
const MEDIUM: &[&str] = &[
    "module",
    "system",
    "integration",
    "dashboard",
    "workflow",
    "several",
    "multiple",
    "end to end",
    "end-to-end",
    "api",
    "service",
    "admin",
    "reports",
    "نظام",
    "لوحه",
    "تكامل",
    "وحده",
    "عده",
];
const LARGE: &[&str] = &[
    "app",
    "application",
    "platform",
    "product",
    "from scratch",
    "whole",
    "entire",
    "full",
    "complete",
    "mvp",
    "rewrite",
    "تطبيق",
    "منصه",
    "منتج",
    "من الصفر",
    "كامل",
    "بالكامل",
];

/// Words that raise the risk. High: money, secrets, production, data loss; medium: accounts,
/// deletion, schemas.
const HIGH_RISK: &[&str] = &[
    "payment",
    "billing",
    "invoice",
    "checkout",
    "credit card",
    "migration",
    "migrate",
    "production",
    "prod ",
    "security",
    "secret",
    "credential",
    "encryption",
    "data loss",
    "lose data",
    "drop table",
    "gdpr",
    "pii",
    "الدفع",
    "دفع",
    "الفواتير",
    "فاتوره",
    "الفوتره",
    "فوتره",
    "ترحيل",
    "الانتاج",
    "الامان",
    "امان",
    "الاسرار",
    "سري",
    "فقدان البيانات",
];
const MEDIUM_RISK: &[&str] = &[
    "auth",
    "login",
    "password",
    "api key",
    "api keys",
    "permission",
    "role",
    "token",
    "delete",
    "remove data",
    "database",
    "schema",
    "session",
    "تسجيل الدخول",
    "كلمه المرور",
    "صلاحيات",
    "حذف",
    "قاعده البيانات",
    "مصادقه",
];

const HOTFIX: &[&str] = &[
    "fix",
    "bug",
    "crash",
    "crashes",
    "broken",
    "error",
    "fails",
    "failing",
    "regression",
    "doesn't work",
    "does not work",
    "not working",
    "typo",
    "اصلاح",
    "اصلح",
    "خطا",
    "عطل",
    "يتعطل",
    "مشكله",
    "لا يعمل",
];
const SCOPE: &[&str] = &[
    "drop ",
    "drop support",
    "remove support",
    "no longer",
    "stop supporting",
    "out of scope",
    "descope",
    "remove the feature",
    "الغاء",
    "حذف دعم",
    "لم نعد",
    "خارج النطاق",
    "ايقاف دعم",
];
const FOUNDATION_VERBS: &[&str] = &[
    "switch",
    "migrate",
    "replace",
    "move from",
    "move to",
    "port to",
    "upgrade",
    "change the",
    "استبدال",
    "استبدل",
    "الانتقال",
    "انتقل",
    "ترقيه",
    "تغيير",
];
const FOUNDATION_NOUNS: &[&str] = &[
    "library",
    "framework",
    "database",
    "orm",
    "stack",
    "state management",
    "state library",
    "architecture",
    "language",
    "runtime",
    "backend",
    "bundler",
    "build system",
    "مكتبه",
    "اطار العمل",
    "قاعده البيانات",
    "البنيه",
    "المعماريه",
    "لغه البرمجه",
];
const CHANGE: &[&str] = &[
    "should be",
    "instead of",
    "rather than",
    "change",
    "modify",
    "update",
    "adjust",
    "make it",
    "يجب ان يكون",
    "بدلا من",
    "بدل",
    "تغيير",
    "تعديل",
    "عدل",
    "غير",
];
const NEW_FEATURE: &[&str] = &[
    "new feature",
    "implement",
    "build",
    "create",
    "introduce",
    "support for",
    "add support",
    "new",
    "ميزه جديده",
    "انشاء",
    "انشئ",
    "بناء",
    "ابن",
    "جديد",
    "جديده",
    "تطوير",
];
const ADDITION: &[&str] = &["add", "extend", "also", "include", "another", "more", "اضافه", "اضف", "زياده", "ايضا"];

/// The words of `list` found in `text` (normalised, padded with spaces so whole words match).
fn found<'a>(text: &str, list: &[&'a str]) -> Vec<&'a str> {
    list.iter().copied().filter(|w| text.contains(&prepare(w))).collect()
}

/// The request text prepared for word matching: normalised, punctuation turned into spaces.
fn prepare(text: &str) -> String {
    let t: String = normalize(text).chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn quote(words: &[&str]) -> String {
    words.iter().take(3).map(|w| format!("\"{}\"", w.trim())).collect::<Vec<_>>().join(", ")
}

/// Classifies a request. `mode` is the submitter's choice; `auto` picks from size and risk.
pub fn classify(text: &str, mode: PlanningMode, cx: Context<'_>) -> Classification {
    let t = prepare(text);
    let words = text.split_whitespace().count();
    let mut why = Vec::new();

    // Size: a score from length, scope words and the attached material.
    let mut score: i32 = match words {
        0..=12 => 0,
        13..=50 => 1,
        51..=200 => 2,
        _ => 3,
    };
    let mut reasons = vec![format!("{words} words")];
    let small = found(&t, SMALL);
    let medium = found(&t, MEDIUM);
    let large = found(&t, LARGE);
    if !large.is_empty() {
        score += 2;
        reasons.push(format!("mentions {}", quote(&large)));
    }
    if !medium.is_empty() {
        score += 1;
        reasons.push(format!("mentions {}", quote(&medium)));
    }
    if !small.is_empty() && large.is_empty() {
        score -= 1;
        reasons.push(format!("mentions {}", quote(&small)));
    }
    let pages: u32 = cx.sources.iter().map(|s| s.pages).sum();
    let n = cx.sources.len();
    if n > 0 {
        reasons.push(format!(
            "{n} attachment{}, {pages} page{}",
            if n == 1 { "" } else { "s" },
            if pages == 1 { "" } else { "s" }
        ));
    }
    if n >= 3 || pages > 10 {
        score += 1;
    }
    if pages > 40 {
        score += 1;
    }
    if cx.empty_project {
        score += 1;
        reasons.push("the project is empty".into());
    }
    let size = match score {
        i32::MIN..=0 => Size::Xs,
        1 => Size::S,
        2 => Size::M,
        3 => Size::L,
        _ => Size::Xl,
    };
    why.push(format!("size {}: {}", size.name(), reasons.join(", ")));

    // Risk: keywords in the request and in what the sources are (not intake's own notes, and not
    // refused files, whose description is about the refusal).
    let digests: String = cx
        .sources
        .iter()
        .filter(|s| s.method != "refused")
        .map(|s| if s.summary.is_empty() { s.digest.as_str() } else { s.summary.as_str() })
        .collect::<Vec<_>>()
        .join(" ");
    let all = format!("{t}{}", prepare(&digests));
    let high = found(&all, HIGH_RISK);
    let med = found(&all, MEDIUM_RISK);
    let suspicious = cx.sources.iter().any(|s| !s.suspicious.is_empty());
    let risk = if !high.is_empty() {
        why.push(format!("risk high: mentions {}", quote(&high)));
        Risk::High
    } else if !med.is_empty() || suspicious {
        why.push(if med.is_empty() {
            "risk medium: a source has suspicious content".to_string()
        } else {
            format!("risk medium: mentions {}", quote(&med))
        });
        Risk::Medium
    } else {
        why.push("risk low: no risky areas mentioned".into());
        Risk::Low
    };

    // Type: the first rule that matches, most specific first.
    let fverbs = found(&t, FOUNDATION_VERBS);
    let fnouns = found(&t, FOUNDATION_NOUNS);
    let (kind, because) = if cx.empty_project {
        (ChangeType::NewProject, "the project has no code yet".to_string())
    } else if !fverbs.is_empty() && !fnouns.is_empty() {
        (ChangeType::FoundationChange, format!("{} a {}", quote(&fverbs), quote(&fnouns)))
    } else if let w @ [_, ..] = found(&t, SCOPE).as_slice() {
        (ChangeType::ScopeChange, quote(w))
    } else if let w @ [_, ..] = found(&t, HOTFIX).as_slice() {
        (ChangeType::Hotfix, quote(w))
    } else if let w @ [_, ..] = found(&t, CHANGE).as_slice() {
        (ChangeType::Change, quote(w))
    } else if let w @ [_, ..] = found(&t, NEW_FEATURE).as_slice() {
        (ChangeType::NewFeature, quote(w))
    } else if let w @ [_, ..] = found(&t, ADDITION).as_slice() {
        (ChangeType::Addition, quote(w))
    } else {
        (ChangeType::NewFeature, "no clearer signal".to_string())
    };
    why.push(format!("type {}: {because}", kind.name()));

    // Mode.
    let mode = if mode == PlanningMode::Auto {
        let base = match size {
            Size::Xs => PlanningMode::Lamha,
            Size::S => PlanningMode::Mujaz,
            Size::M | Size::L => PlanningMode::Mufassal,
            Size::Xl => PlanningMode::Shamil,
        };
        if risk == Risk::High && base != PlanningMode::Shamil {
            why.push(format!(
                "mode {}: {} for size {}, one level deeper for high risk",
                base.bump().name(),
                base.name(),
                size.name()
            ));
            base.bump()
        } else {
            why.push(format!("mode {}: auto, for size {}", base.name(), size.name()));
            base
        }
    } else {
        why.push(format!("mode {}: chosen by the submitter", mode.name()));
        mode
    };
    Classification { classification: CLASSIFICATION_SCHEMA, size, risk, kind, mode, why }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Confidence, SourceKind, Structure};

    fn c(text: &str) -> Classification {
        classify(text, PlanningMode::Auto, Context::default())
    }

    fn source(pages: u32, digest: &str) -> SourceRecord {
        SourceRecord {
            id: "SRC1".into(),
            name: "spec.pdf".into(),
            path: "spec.pdf".into(),
            kind: SourceKind::Pdf,
            size: 1,
            sha256: String::new(),
            pages,
            structure: Structure::default(),
            summary: String::new(),
            digest: digest.into(),
            method: "text-layer".into(),
            confidence: Confidence::High,
            page_reads: Vec::new(),
            cost_usd: 0.0,
            flags: Vec::new(),
            needs: Vec::new(),
            suspicious: Vec::new(),
            requests: Vec::new(),
            added_unix: 0,
        }
    }

    #[test]
    fn the_classification_table() {
        // (text, size, risk, type, mode)
        let table = [
            ("Fix typo in README", "XS", "low", "hotfix", "lamha"),
            ("Login crashes on empty password", "XS", "medium", "hotfix", "lamha"),
            ("Add a warning at 80% of the spend cap", "XS", "low", "addition", "lamha"),
            (
                "Add spend caps per API key, with a dashboard that shows each key's spend and a warning email at 80%",
                "M",
                "medium",
                "addition",
                "mufassal",
            ),
            ("Caps should be per project, not per key", "XS", "low", "change", "lamha"),
            ("Drop mobile support", "XS", "low", "scope_change", "lamha"),
            ("Switch the state library to Riverpod", "XS", "low", "foundation_change", "lamha"),
            ("Implement Stripe payment checkout for the cart page", "XS", "high", "new_feature", "mujaz"),
            (
                "Build a complete platform for clinics from scratch: booking, patient records, billing, reports, an admin \
                 dashboard and a mobile app for patients, with roles for doctors, nurses and reception.",
                "XL",
                "high",
                "new_feature",
                "shamil",
            ),
            ("أصلح خطأ في صفحة تسجيل الدخول", "XS", "medium", "hotfix", "lamha"),
            ("أضف تنبيها عند 80٪ من الحد", "XS", "low", "addition", "lamha"),
            ("استبدال مكتبة إدارة الحالة", "XS", "low", "foundation_change", "lamha"),
            ("إنشاء نظام دفع جديد للمتجر", "S", "high", "new_feature", "mufassal"),
        ];
        for (text, size, risk, kind, mode) in table {
            let got = c(text);
            assert_eq!(
                (got.size.name(), got.risk.name(), got.kind.name(), got.mode.name()),
                (size, risk, kind, mode),
                "{text}: {:?}",
                got.why
            );
            assert_eq!(got.why.len(), 4, "a reason for each choice");
        }
    }

    #[test]
    fn arabic_billing_is_high_risk() {
        let c = classify("أصلح خطأ عرض الحد في صفحة الفوترة", PlanningMode::Auto, Context::default());
        assert_eq!((c.risk, c.kind), (Risk::High, ChangeType::Hotfix), "{:?}", c.why);
    }

    #[test]
    fn sources_and_empty_projects_count() {
        let big = [source(60, "SRC1 · spec.pdf · PDF: 60 pages")];
        let got =
            classify("Add spend caps per key", PlanningMode::Auto, Context { sources: &big, empty_project: false });
        assert_eq!(got.size, Size::M, "{:?}", got.why);
        assert!(got.why[0].contains("1 attachment, 60 pages"));
        let risky = [source(1, "SRC1 · billing.md · Markdown document titled \"Billing\"")];
        assert_eq!(
            classify("Add caps", PlanningMode::Auto, Context { sources: &risky, empty_project: false }).risk,
            Risk::High
        );
        let fresh = classify("A todo list", PlanningMode::Auto, Context { sources: &[], empty_project: true });
        assert_eq!((fresh.kind, fresh.size), (ChangeType::NewProject, Size::S));
    }

    #[test]
    fn a_chosen_mode_is_kept_and_high_risk_bumps_auto_once() {
        let got = classify("Fix typo", PlanningMode::Shamil, Context::default());
        assert_eq!(got.mode, PlanningMode::Shamil);
        assert!(got.why[3].contains("chosen by the submitter"));
        let got = c("Fix the production payment crash");
        assert_eq!((got.size, got.risk, got.mode), (Size::Xs, Risk::High, PlanningMode::Mujaz));
        assert!(got.why[3].contains("one level deeper"), "{:?}", got.why);
    }
}
