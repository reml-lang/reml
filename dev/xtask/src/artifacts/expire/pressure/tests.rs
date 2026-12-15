use super::*;
use serde_json::Value;
use std::path::PathBuf;
use time::Duration;

const SPACE: &str = "[space]\ncritical_gib=100\nrecover_gib=200\nnormal_gib=300\n";

fn with_batch(test: impl FnOnce(Batch)) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let policy = root.join("policy.toml");
    fs::write(
        &policy,
        format!(
            "{}\n{SPACE}",
            include_str!("../../../../../storage/cleanup.toml")
        ),
    )
    .unwrap();
    test(Batch {
        root: &root,
        device: root.metadata().unwrap().dev(),
        policy: &policy,
        catalog: None,
        now: OffsetDateTime::now_utc() + Duration::days(2),
        reserved: 10 * GIB,
        required: 60 * GIB,
    });
}

fn register(root: &Path, keep: bool) -> PathBuf {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let mut args = vec![
        "--runs".into(),
        root.display().to_string(),
        "--input".into(),
        "Cargo.lock".into(),
    ];
    if keep {
        args.push("--keep".into());
    }
    args.extend(["--","sh","-ec",r#"cd "$CARGO_TARGET_DIR"; mkdir debug; touch debug/.cargo-lock; echo cache > debug/item"#].map(String::from));
    let before: BTreeSet<_> = fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    crate::artifacts::run::execute(&repo, &args).unwrap();
    fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| !before.contains(p))
        .unwrap()
        .join("ledger.json")
}

fn simulate(batch: &Batch, ledgers: &[&Path], readings: &[u64], succeeds: bool) -> Vec<Value> {
    let file = batch.root.join("events");
    let mut log = File::create(&file).unwrap();
    let mut samples = readings.iter();
    let result = batch.control(ledgers, Some(&mut log), || {
        Ok(*samples.next().expect("unexpected measurement"))
    });
    assert_eq!(result.unwrap() == 0, succeeds);
    assert!(samples.next().is_none());
    fs::read_to_string(file)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn boundaries_count_reservations_once_and_preserve_deficits() {
    use Level::*;
    with_batch(|batch| {
        let limits = Thresholds {
            critical_gib: 100,
            recover_gib: 200,
            normal_gib: 300,
        };
        for (n, below, at) in [
            (100, Critical, Recover),
            (200, Recover, Inspect),
            (300, Inspect, Normal),
        ] {
            let boundary = n * GIB + batch.reserved;
            assert_eq!(batch.reading(limits, boundary - 1).level, below);
            assert_eq!(batch.reading(limits, boundary).level, at);
            assert_eq!(batch.reading(limits, boundary + 1).level, at);
        }
        let insufficient = batch.reading(limits, 5 * GIB);
        assert_eq!(insufficient.effective_bytes, -5 * i128::from(GIB));
        assert_eq!(insufficient.required_shortfall_bytes, i128::from(65 * GIB));
        assert_eq!(insufficient.target_shortfall_bytes, i128::from(305 * GIB));
        assert_eq!(batch.reading(limits, 70 * GIB).required_shortfall_bytes, 0);
    });
}

#[test]
fn non_urgent_levels_and_concurrent_recovery_leave_candidates_intact() {
    with_batch(|batch| {
        let ledger = register(batch.root, false);
        for (samples, reason) in [
            (vec![310 * GIB], "normal"),
            (vec![210 * GIB], "inspect_only"),
            (vec![100 * GIB, 310 * GIB], "recovered"),
        ] {
            let events = simulate(&batch, &[&ledger], &samples, true);
            assert_eq!(events[0]["order"].as_array().unwrap().len(), 1);
            assert_eq!(events.last().unwrap()["reason"], reason);
            assert_eq!(events.last().unwrap()["removed"], 0);
        }
        assert!(ledger.with_file_name("target/debug/item").exists());
    });
}

#[test]
fn invalid_policy_duplicate_or_foreign_run_fails_before_processing() {
    with_batch(|batch| {
        let ledger = register(batch.root, false);
        assert!(batch.run(&[&ledger, &ledger], true).is_err());
        assert!(Batch {
            device: batch.device + 1,
            ..batch
        }
        .run(&[&ledger], true)
        .is_err());
        let baseline = fs::read_to_string(batch.policy).unwrap();
        for text in [
            baseline.replace("critical_gib=100", "critical_gib=0"),
            baseline.replace("normal_gib=300", "normal_gib=200"),
            baseline.replace(SPACE, ""),
        ] {
            fs::write(batch.policy, text).unwrap();
            assert!(batch.run(&[&ledger], true).is_err());
        }
        assert!(ledger.with_file_name("target/debug/item").exists());
    });
}

#[test]
fn no_eligible_output_reports_unmet_request() {
    with_batch(|batch| {
        let keep = register(batch.root, true);
        let events = simulate(&batch, &[&keep], &[65 * GIB], false);
        assert_eq!(events[0]["order"], json!([]));
        let end = events.last().unwrap();
        assert_eq!(end["reason"], "exhausted");
        assert_eq!(end["reading"]["required_shortfall_bytes"], 5 * GIB);
        assert!(keep.with_file_name("target/debug/item").exists());
    });
}

#[cfg(target_os = "macos")]
#[test]
fn recovery_during_final_check_cancels_the_move() {
    with_batch(|batch| {
        let ledger = register(batch.root, false);
        let events = simulate(&batch, &[&ledger], &[80 * GIB, 80 * GIB, 310 * GIB], true);
        assert_eq!(events.last().unwrap()["reason"], "recovered");
        assert_eq!(events.last().unwrap()["removed"], 0);
        assert!(ledger.with_file_name("target/debug/item").exists());
    });
}

#[cfg(target_os = "macos")]
#[test]
fn only_measured_recovery_stops_a_started_batch() {
    with_batch(|batch| {
        let mut items = [
            register(batch.root, false),
            register(batch.root, false),
            register(batch.root, false),
        ];
        items.sort();
        let ledgers: Vec<_> = items.iter().rev().map(|p| p.as_path()).collect();
        let events = simulate(
            &batch,
            &ledgers,
            &[
                150 * GIB,
                150 * GIB,
                150 * GIB,
                150 * GIB,
                230 * GIB,
                230 * GIB,
                310 * GIB,
            ],
            true,
        );
        let steps: Vec<_> = events
            .iter()
            .filter(|e| e["status"] == "remeasured")
            .collect();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0]["delta_bytes"], 0);
        assert!(steps[0]["actual_minus_estimate_bytes"].as_i64().unwrap() < 0);
        assert_eq!(events.last().unwrap()["reason"], "recovered");
        for (i, p) in items.iter().enumerate() {
            assert_eq!(p.with_file_name("target").exists(), i == 2);
            assert!(p.is_file());
        }
    });
}
