//! 同じオフライン入力を公開 CLI とパッケージ API に与える試験。

use super::*;
use serde_json::{json, Value};
use std::process::{Command, Output};
use std::time::Duration;

struct AbiValue(*mut c_void);

impl Drop for AbiValue {
    fn drop(&mut self) {
        reml_profile_package_value_release_v1(self.0);
    }
}

impl AbiValue {
    fn text(value: &str) -> Self {
        Self(unsafe { crate::runtime_box_string(value) })
    }

    fn integer(value: i64) -> Self {
        Self(unsafe { crate::reml_box_i64(value) })
    }

    fn boolean(value: bool) -> Self {
        Self(unsafe { crate::reml_box_bool(u8::from(value)) })
    }

    fn record(fields: Vec<Self>) -> Self {
        let mut values = fields.iter().map(|field| field.0).collect::<Vec<_>>();
        Self(unsafe { crate::reml_record_from(values.len() as i64, values.as_mut_ptr()) })
    }

    fn result(&self) -> Result<*mut c_void, (i32, String)> {
        unsafe {
            let payload = crate::reml_adt_payload(self.0);
            if crate::reml_is_ctor_tag(self.0, 0) {
                return Ok(payload);
            }
            assert!(crate::reml_is_ctor_tag(self.0, 1));
            let tag = (0..=21)
                .find(|tag| crate::reml_is_ctor_tag(payload, *tag))
                .expect("PackageError のタグ");
            let detail = text(crate::reml_adt_payload(payload)).unwrap_or_default();
            Err((tag, detail))
        }
    }
}

fn api(
    index: &Path,
    roots: &[(&str, &str)],
    existing: Option<&str>,
    update: Option<(&str, &str)>,
    policy: Policy,
) -> Result<String, (i32, String)> {
    let snapshot = AbiValue::text(&fs::read_to_string(index).unwrap());
    let index = AbiValue(reml_profile_package_index_from_json_v1(snapshot.0));
    let previous = existing.map(|document| {
        let input = AbiValue::text(document);
        AbiValue(reml_profile_package_lock_from_json_v1(input.0))
    });
    let permit = AbiValue::boolean(policy.allow_downgrade);
    let limits = AbiValue::record(vec![
        AbiValue(crate::p50_deadline_owner(Duration::from_secs(30))),
        AbiValue::integer(policy.max_candidates as i64),
        AbiValue::integer(policy.max_backtracks as i64),
        AbiValue::boolean(policy.allow_prerelease),
    ]);
    let index = index.result()?;
    let result;
    let lock = if let Some((package, requirement)) = update {
        let request = AbiValue::record(vec![
            AbiValue::record(vec![AbiValue::text(package)]),
            AbiValue::record(vec![AbiValue::text(requirement)]),
            AbiValue::text(&digest(existing.unwrap().as_bytes())),
            AbiValue::boolean(policy.allow_downgrade),
        ]);
        result = AbiValue(reml_profile_package_update_v1(
            previous.as_ref().unwrap().result()?,
            request.0,
            index,
            limits.0,
        ));
        result.result()?
    } else {
        let dependencies = roots
            .iter()
            .map(|(name, requirement)| {
                AbiValue::record(vec![
                    AbiValue::record(vec![AbiValue::text(name)]),
                    AbiValue::record(vec![AbiValue::text(requirement)]),
                ])
            })
            .collect::<Vec<_>>();
        let mut dependencies = dependencies.iter().map(|value| value.0).collect::<Vec<_>>();
        let array = AbiValue(unsafe {
            crate::reml_array_from(dependencies.len() as i64, dependencies.as_mut_ptr())
        });
        let manifest = AbiValue::record(vec![
            AbiValue::text("fixture"),
            AbiValue::text("1.0.0"),
            array,
        ]);
        let profile = AbiValue::record(vec![AbiValue::text("reml.canonical")]);
        let validation = AbiValue::record(vec![
            AbiValue::integer(64),
            AbiValue::integer(128),
            AbiValue::integer(8),
        ]);
        let validated = AbiValue(reml_profile_package_validate_v1(
            manifest.0,
            profile.0,
            validation.0,
        ));
        let manifest = validated.result()?;
        let resolution = AbiValue(match &previous {
            Some(lock) => reml_profile_package_resolve_with_lock_v1(
                manifest,
                index,
                lock.result()?,
                limits.0,
                permit.0,
            ),
            None => reml_profile_package_resolve_v1(manifest, index, limits.0),
        });
        result = AbiValue(reml_profile_package_lock_v1(resolution.result()?));
        result.0
    };
    let canonical = AbiValue(reml_profile_package_lock_json_v1(lock));
    Ok(unsafe { text(canonical.result()?) }.expect("ロックの UTF-8 文字列"))
}

fn release(version: &str, dependencies: Value) -> Value {
    json!({"version":version,"checksum":format!("sha256:{}", "a".repeat(64)), "dependencies":dependencies})
}

fn versions(document: &str) -> BTreeMap<String, String> {
    serde_json::from_str::<LockFile>(document)
        .unwrap()
        .packages
        .into_iter()
        .map(|package| (package.name, package.version))
        .collect()
}

fn report(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
#[ignore = "ビルド済みの公開CLIを REML_PACKAGE_RESOLUTION_CLI で指定する"]
fn n156_cli_and_public_package_api_produce_the_same_locks_and_failures() {
    let cli = std::env::var_os("REML_PACKAGE_RESOLUTION_CLI").expect("公開CLIの絶対パス");
    let directory = tempfile::tempdir().unwrap();
    let project = directory.path().join("workspace");
    let index = directory.path().join("snapshot.json");
    let lock_path = project.join("reml.lock");
    let manifest_path = project.join("reml.toml");
    let run = |arguments: &[&str]| {
        Command::new(&cli)
            .args(arguments)
            .arg("--offline-index")
            .arg(&index)
            .arg("--project")
            .arg(&project)
            .args(["--output", "json"])
            .output()
            .unwrap()
    };
    assert!(Command::new(&cli)
        .arg("new")
        .arg(&project)
        .output()
        .unwrap()
        .status
        .success());
    let mut snapshot = json!({"packages": {
        "z-app": [release("1.0.0", json!({"a-util":"^2"}))],
        "a-util": [release("2.1.0", json!({})), release("1.6.0", json!({}))],
        "b-held": [release("1.0.0", json!({}))]
    }});
    let save = |snapshot: &Value| fs::write(&index, snapshot.to_string()).unwrap();
    save(&snapshot);
    let policy = Policy {
        allow_prerelease: true,
        ..Policy::default()
    };
    report(run(&["add", "z-app@^1", "--allow-prerelease"]));
    let initial = fs::read_to_string(&lock_path).unwrap();
    assert_eq!(
        initial,
        api(&index, &[("z-app", "^1")], None, None, policy).unwrap()
    );
    report(run(&["add", "b-held@^1", "--allow-prerelease"]));
    let initial = fs::read_to_string(&lock_path).unwrap();
    assert_eq!(
        initial,
        api(
            &index,
            &[("z-app", "^1"), ("b-held", "^1")],
            None,
            None,
            policy
        )
        .unwrap()
    );

    snapshot["packages"]["z-app"]
        .as_array_mut()
        .unwrap()
        .extend([
            release("1.9.0-beta", json!({"a-util":"^2"})),
            release("1.5.0", json!({"a-util":"^1"})),
        ]);
    snapshot["packages"]["b-held"]
        .as_array_mut()
        .unwrap()
        .push(release("1.1.0", json!({})));
    snapshot["packages"]["a-fresh"] = json!([
        release("1.9.0-beta", json!({})),
        release("1.2.0", json!({"b-held":"^1.1"})),
        release("1.1.0", json!({}))
    ]);
    snapshot["packages"]["c-conflict"] = json!([release("1.0.0", json!({"a-util":"=9.0.0"}))]);
    snapshot["packages"]["d-alternative"] = json!([
        release("2.0.0", json!({"a-util":"=9.0.0"})),
        release("1.0.0", json!({"a-util":"^1"}))
    ]);
    save(&snapshot);

    let roots = [("z-app", "^1"), ("b-held", "^1"), ("a-fresh", "*")];
    let before = fs::read(&manifest_path).unwrap();
    let add_preview = report(run(&["add", "a-fresh", "--allow-prerelease", "--dry-run"]));
    assert_eq!(fs::read(&manifest_path).unwrap(), before);
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), initial);
    let added = api(&index, &roots, Some(&initial), None, policy).unwrap();
    assert_eq!(
        add_preview["lock"],
        serde_json::from_str::<Value>(&added).unwrap()
    );
    assert_eq!(
        versions(&added),
        BTreeMap::from([
            ("a-util".into(), "2.1.0".into()),
            ("b-held".into(), "1.0.0".into()),
            ("a-fresh".into(), "1.1.0".into()),
            ("z-app".into(), "1.0.0".into()),
        ])
    );
    report(run(&["add", "a-fresh", "--allow-prerelease"]));
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), added);

    let before = fs::read(&manifest_path).unwrap();
    let denial = run(&["update", "z-app", "--allow-prerelease"]);
    assert_eq!(denial.status.code(), Some(1));
    let (tag, message) =
        api(&index, &roots, Some(&added), Some(("z-app", "^1")), policy).unwrap_err();
    assert_eq!(tag, ErrorKind::DowngradePermissionRequired as i32);
    assert_eq!(String::from_utf8(denial.stderr).unwrap().trim(), message);
    assert!(
        message.contains("a-util 2.1.0 -> 1.6.0") && message.contains("z-app (^1)"),
        "{message}"
    );
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), added);
    assert_eq!(fs::read(&manifest_path).unwrap(), before);

    let preview = report(run(&[
        "update",
        "z-app",
        "--allow-prerelease",
        "--allow-downgrade",
        "--dry-run",
    ]));
    let allowed = api(
        &index,
        &roots,
        Some(&added),
        Some(("z-app", "^1")),
        Policy {
            allow_downgrade: true,
            ..policy
        },
    )
    .unwrap();
    assert_eq!(
        preview["lock"],
        serde_json::from_str::<Value>(&allowed).unwrap()
    );
    assert_eq!(preview["applied"], false);
    let changes = preview["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(
        changes[0],
        json!({
            "package":"a-util","before":"2.1.0","after":"1.6.0","reason":"constraints",
            "requirements":[{"required_by":"z-app","requirement":"^1"}]
        })
    );
    assert_eq!(changes[1]["package"], "z-app");
    assert_eq!(changes[1]["reason"], "explicit_update");
    assert_eq!(changes[1]["after"], "1.5.0");
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), added);
    assert_eq!(fs::read(&manifest_path).unwrap(), before);
    report(run(&[
        "update",
        "z-app",
        "--allow-prerelease",
        "--allow-downgrade",
    ]));
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), allowed);

    let before = fs::read(&manifest_path).unwrap();
    let mut conflict_roots = roots.to_vec();
    conflict_roots.push(("c-conflict", "*"));
    let mut backtrack_roots = roots.to_vec();
    backtrack_roots.push(("d-alternative", "*"));
    for (args, requirements, limits, tag, code) in [
        (
            vec!["add", "c-conflict"],
            &conflict_roots,
            policy,
            ErrorKind::ResolutionFailed,
            "resolver.conflict",
        ),
        (
            vec!["add", "d-alternative", "--max-candidates", "1"],
            &backtrack_roots,
            Policy {
                max_candidates: 1,
                ..policy
            },
            ErrorKind::LimitExceeded,
            "resolver.limit_exceeded: max_candidates",
        ),
        (
            vec!["add", "d-alternative", "--max-backtracks", "0"],
            &backtrack_roots,
            Policy {
                max_backtracks: 0,
                ..policy
            },
            ErrorKind::LimitExceeded,
            "resolver.limit_exceeded: max_backtracks",
        ),
    ] {
        let mut args = args;
        args.push("--allow-prerelease");
        let failure = run(&args);
        assert_eq!(failure.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&failure.stderr).starts_with(code),
            "{failure:?}"
        );
        assert_eq!(
            api(&index, requirements, Some(&allowed), None, limits)
                .unwrap_err()
                .0,
            tag as i32
        );
        assert_eq!(fs::read_to_string(&lock_path).unwrap(), allowed);
        assert_eq!(fs::read(&manifest_path).unwrap(), before);
    }
    report(run(&["add", "d-alternative", "--allow-prerelease"]));
    let final_lock = fs::read_to_string(&lock_path).unwrap();
    assert_eq!(
        final_lock,
        api(&index, &backtrack_roots, Some(&allowed), None, policy).unwrap()
    );
    assert_eq!(versions(&final_lock)["d-alternative"], "1.0.0");

    snapshot["packages"]["a-util"]
        .as_array_mut()
        .unwrap()
        .push(release("1.8.0", json!({})));
    save(&snapshot);
    let before = fs::read(&manifest_path).unwrap();
    report(run(&["update", "a-util@^1.8", "--allow-prerelease"]));
    let transitive = fs::read_to_string(&lock_path).unwrap();
    assert_eq!(
        transitive,
        api(
            &index,
            &backtrack_roots,
            Some(&final_lock),
            Some(("a-util", "^1.8")),
            policy,
        )
        .unwrap()
    );
    assert_eq!(versions(&transitive)["a-util"], "1.8.0");
    assert_eq!(fs::read(&manifest_path).unwrap(), before);
}
