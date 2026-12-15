//! 公開CLIで対象・締め時点・欠測がKPIとリスク判定に反映されることを確認する。

use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

fn observed_case() -> Value {
    let attempt = |number, recorded_at, result, build, test| {
        json!({
            "number":number,"recorded_at":recorded_at,"result":result,
            "jobs":{"build":build,"test":test}
        })
    };
    let mut ci = Vec::new();
    for id in 1..=100 {
        let results = match id {
            1 => vec![
                attempt(1, 213, "failure", "success", "failure"),
                attempt(2, 218, "success", "success", "success"),
                attempt(3, 320, "failure", "failure", "failure"),
            ],
            2..=90 => vec![attempt(1, 213, "success", "success", "success")],
            91..=93 => vec![attempt(1, 213, "failure", "failure", "skipped")],
            94 => vec![attempt(1, 213, "cancelled", "cancelled", "skipped")],
            95 => vec![attempt(1, 213, "success", "success", "skipped")],
            96 => vec![attempt(1, 213, "running", "success", "running")],
            _ => vec![],
        };
        ci.push(json!({"id":id,"workflow":"checks","started_at":210,"attempts":results}));
    }
    ci.push(json!({"id":1,"workflow":"checks","started_at":210,
        "attempts":[attempt(2, 219, "success", "success", "success")]}));
    ci.push(json!({"id":101,"workflow":"unselected","started_at":210,"attempts":[]}));
    ci.push(json!({"id":102,"workflow":"checks","started_at":300,"attempts":[]}));
    let missed = |start, end, id| {
        json!({
            "window":{"start":start,"end":end,"cutoff":end},
            "ci":[{"id":id,"workflow":"checks","started_at":start+1,"attempts":[
                attempt(1,start+3,"failure","failure","skipped")
            ]}]
        })
    };
    json!({
        "schema":"reml.roadmap-kpi-request/1",
        "release":"phase-1",
        "roadmap_commands":["run","build","future","ai","unconfirmed"],
        "workflows":{"checks":["build","test"]},
        "tutorial":{"version":"2","final_step":"finished"},
        "targets":{"cli":80,"ci":95,"tutorial":50},
        "risk_after_missed_periods":2,
        "periods":[missed(0,100,501),missed(100,200,502),{
            "window":{"start":200,"end":300,"cutoff":305},
            "cli":[
                {"id":"run","recorded_at":179,"state":"accepted","public_acceptance":"fixture:run"},
                {"id":"build","recorded_at":211,"state":"partial"},
                {"id":"future","recorded_at":211,"state":"planned"},
                {"id":"ai","recorded_at":211,"state":"deferred"},
                {"id":"unconfirmed","recorded_at":211,"state":"accepted"},
                {"id":"build","recorded_at":306,"state":"accepted","public_acceptance":"fixture:after-cutoff"},
                {"id":"off-roadmap","recorded_at":210,"state":"accepted","public_acceptance":"fixture:other-release"}
            ],
            "ci":ci,
            "tutorial":[
                {"id":"finished","version":"2","consented":true,"started_at":200,"steps":[
                    {"name":"finished","occurred_at":260,"recorded_at":265},
                    {"name":"finished","occurred_at":262,"recorded_at":265}
                ]},
                {"id":"open","version":"2","consented":true,"started_at":210,
                    "steps":[{"name":"finished","occurred_at":300,"recorded_at":301}]},
                {"id":"no-completion-data","version":"2","consented":true,"started_at":211},
                {"id":"no-consent","version":"2","consented":false,"started_at":214,"steps":[]},
                {"id":"not-started","version":"2","consented":true,"steps":[]},
                {"id":"old-version","version":"1","consented":true,"started_at":220,"steps":[]},
                {"id":"earlier","version":"2","consented":true,"started_at":195,"steps":[]}
            ]
        }]
    })
}

fn report(path: &Path, input: &Value) -> Value {
    std::fs::write(path, input.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["release", "kpi", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn roadmap_kpi_uses_frozen_scopes_and_counts_only_confirmed_runs_and_starts() {
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().join("request.json");
    let input = observed_case();
    let result = report(&path, &input);
    assert_eq!(result["release"], "phase-1");
    let last = &result["periods"][2];
    assert_eq!(last["cli"]["denominator"], 5);
    assert_eq!(last["cli"]["numerator"], 1);
    assert_eq!(
        last["cli"]["counts"],
        json!({"accepted":1,"partial":1,"planned":1,"deferred":1,"unknown":1})
    );
    assert_eq!(last["cli"]["verdict"], "missed");
    assert_eq!(last["ci"]["denominator"], 100);
    assert_eq!(last["ci"]["numerator"], 90);
    assert_eq!(last["ci"]["missing"], 5);
    assert_eq!(last["ci"]["possible_percent"], json!([90.0, 95.0]));
    assert_eq!(
        last["ci"]["counts"],
        json!({
            "first_success":89,"retry_success":1,"failure":3,"cancelled":1,"skipped_required":1,"unknown":5
        })
    );
    assert_eq!(last["ci"]["verdict"], "pending");
    assert_eq!(last["tutorial"]["denominator"], 3);
    assert_eq!(last["tutorial"]["numerator"], 1);
    assert_eq!(last["tutorial"]["missing"], 1);
    assert_eq!(last["tutorial"]["verdict"], "pending");
    assert_eq!(result["periods"][0]["tutorial"]["verdict"], "unavailable");
    assert_eq!(result["periods"][0]["tutorial"]["denominator"], Value::Null);
    assert_eq!(result["risk"]["ci"]["raise_level"], false);

    let mut previous = input;
    previous["periods"].as_array_mut().unwrap().truncate(2);
    let result = report(&path, &previous);
    assert_eq!(result["risk"]["ci"]["consecutive_missed_periods"], 2);
    assert_eq!(result["risk"]["ci"]["raise_level"], true);
    assert_eq!(result["risk"]["tutorial"]["raise_level"], false);
}

#[test]
fn roadmap_kpi_reports_achieved_with_missing_data_when_the_lower_bound_is_enough() {
    let fixture = tempfile::tempdir().unwrap();
    let path = fixture.path().join("request.json");
    let mut input = observed_case();
    input["targets"]["ci"] = 90.into();
    input["periods"][2]["tutorial"] = json!([
        {"id":"no-start","version":"2","consented":true,"steps":[]}
    ]);
    let result = report(&path, &input);
    assert_eq!(result["periods"][2]["ci"]["verdict"], "achieved");
    let tutorial = &result["periods"][2]["tutorial"];
    assert_eq!(tutorial["verdict"], "unavailable");
    assert!(tutorial["observed_percent"].is_null());
    assert_eq!(tutorial["denominator"], 0);
}
