use super::*;
use serde_json::{json, Value};
use Outcome::*;

const START: &str = "2026-01-01T00:00:00Z";

fn entry(kind: &str, evidence: &[&str]) -> Value {
    json!({
        "id":"trial", "path":"out", "state":"idle",
        "purpose": if kind=="temporary" {"temporary"} else {"reusable"},
        "last_used": START, "events": { (kind): START }, "evidence": evidence
    })
}

fn decide(value: &Value, elapsed: Duration) -> Decision {
    let item: Entry = serde_json::from_value(value.clone()).unwrap();
    item.decide(
        &Policy::load(None).unwrap(),
        timestamp(Some(START)).unwrap() + elapsed,
    )
}

#[test]
fn all_deadlines_are_inclusive_and_require_evidence() {
    let cases: &[(&str, i64, &[&str])] = &[
        (
            "temporary",
            24,
            &["completed", "results_saved", "dedicated_output"],
        ),
        (
            "object",
            24,
            &["final_exists", "unreferenced", "debug_unreferenced"],
        ),
        ("incremental", 72, &["newer_session"]),
        ("incremental", 72, &["retired"]),
        ("test_binary", 168, &["unreferenced", "reproducible"]),
        (
            "obsolete",
            168,
            &["retired", "configuration_verified", "unreferenced"],
        ),
        (
            "dependency",
            336,
            &["unreferenced", "dependencies_locked", "sources_available"],
        ),
        ("log", 720, &[]),
    ];
    for &(kind, hours, evidence) in cases {
        let value = entry(kind, evidence);
        let due = Duration::hours(hours);
        assert_eq!(decide(&value, due - Duration::NANOSECOND).outcome, Retain);
        for at in [due, due + Duration::NANOSECOND] {
            let result = decide(&value, at);
            assert_eq!(
                result.outcome,
                if kind == "log" { Archive } else { Candidate }
            );
            assert!(!result.reason.is_empty());
        }
        for absent in evidence {
            let partial = evidence
                .iter()
                .copied()
                .filter(|v| v != absent)
                .collect::<Vec<_>>();
            let held = decide(&entry(kind, &partial), due);
            assert_eq!(held.outcome, Undetermined);
            assert!(held.reason.starts_with("missing:"));
        }
    }
}

#[test]
fn latest_use_and_each_event_set_the_longest_deadline() {
    let mut v = entry(
        "temporary",
        &[
            "completed",
            "results_saved",
            "dedicated_output",
            "reproducible",
            "unreferenced",
        ],
    );
    v["last_used"] = json!("2026-01-03T09:00:00+09:00");
    v["events"]["test_binary"] = json!("2026-01-02T00:00:00Z");
    let d = decide(&v, Duration::days(8));
    assert_eq!(d.outcome, Retain);
    assert_eq!(d.expires_at.unwrap(), "2026-01-10T00:00:00Z");
    assert_eq!(decide(&v, Duration::days(9)).outcome, Candidate);
    v["events"]["temporary"] = json!("2026-01-10T00:00:00Z");
    assert_eq!(decide(&v, Duration::days(9)).outcome, Retain);
    v["events"]["log"] = json!(START);
    assert_eq!(decide(&v, Duration::days(40)).outcome, Archive);
}

#[test]
fn no_implicit_expiry_for_unknown_or_protected_items() {
    let valid = entry(
        "temporary",
        &["completed", "results_saved", "dedicated_output"],
    );
    let at = Duration::days(50);
    for (key, value, outcome) in [
        ("keep", json!(true), Protected),
        ("purpose", json!("archive"), Protected),
        ("purpose", json!("protected"), Protected),
        ("purpose", json!("reusable"), Protected),
        ("purpose", json!("unknown"), Undetermined),
        ("state", json!("active"), Protected),
        ("state", json!("failed"), Undetermined),
        ("state", json!("interrupted"), Undetermined),
        ("state", Value::Null, Undetermined),
        ("last_used", Value::Null, Undetermined),
        ("last_used", json!("bad"), Undetermined),
        ("last_used", json!("2027-01-01T00:00:00Z"), Undetermined),
        ("events", json!({"temporary":null}), Undetermined),
        (
            "events",
            json!({"temporary":START,"unknown":START}),
            Undetermined,
        ),
        ("events", json!({"incremental":START}), Undetermined),
    ] {
        let mut v = valid.clone();
        v[key] = value;
        let d = decide(&v, at);
        assert_eq!(d.outcome, outcome);
        assert!(!d.reason.is_empty());
    }
}

#[test]
fn invalid_policies_fail_closed_and_overrides_affect_the_deadline() {
    for text in ["version = 2", "temporary = 0", "other = 24"] {
        assert!(Policy::load(Some(&DEFAULTS.replace("temporary = 24", text))).is_err());
    }
    let policy = Policy::load(Some(
        &DEFAULTS.replace("incremental = 72", "incremental = 96"),
    ))
    .unwrap();
    let item: Entry = serde_json::from_value(entry("incremental", &["retired"])).unwrap();
    assert_eq!(
        item.decide(
            &policy,
            timestamp(Some(START)).unwrap() + Duration::hours(72)
        )
        .outcome,
        Retain
    );
}
