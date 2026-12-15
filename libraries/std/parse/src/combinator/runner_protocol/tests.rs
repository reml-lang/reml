//! Independent copy of the original public runner protocol.
use super::super::*;
fn before_run<T>(parser: &Parser<T>, input: &str, cfg: &RunConfig) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let mut state = ParseState::new(input, cfg.clone());
    if std::env::var("REML_PARSE_DEBUG_CST").is_ok() {
        eprintln!("[combinator::run] parser.parse enter");
    }
    run_with_state(parser, &mut state, cfg)
}
fn before_run_shared<T>(parser: &Parser<T>, input: Arc<str>, cfg: &RunConfig) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let mut state = ParseState::new_shared(input, cfg.clone());
    run_with_state(parser, &mut state, cfg)
}
fn before_run_with_cst<T>(
    parser: &Parser<T>,
    input: &str,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let cst_cfg = enable_cst_config(cfg);
    let mut state = ParseState::new(input, cst_cfg.clone());
    if debug_cst {
        eprintln!("[combinator::run_with_cst] parser.parse enter");
    }
    run_with_state_cst(parser, &mut state, &cst_cfg)
}
fn before_run_with_cst_shared<T>(
    parser: &Parser<T>,
    input: Arc<str>,
    cfg: &RunConfig,
) -> ParseResult<CstOutput<T>>
where
    T: Clone + Send + Sync + 'static,
{
    let debug_cst = std::env::var("REML_PARSE_DEBUG_CST").is_ok();
    let cst_cfg = enable_cst_config(cfg);
    let mut state = ParseState::new_shared(input, cst_cfg.clone());
    if debug_cst {
        eprintln!("[combinator::run_with_cst_shared] parser.parse enter");
    }
    run_with_state_cst(parser, &mut state, &cst_cfg)
}
fn before_run_with_default<T>(parser: &Parser<T>, input: &str) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    run(parser, input, &RunConfig::default())
}
fn before_run_with_recovery<T>(parser: &Parser<T>, input: &str) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    run_with_recovery_config(parser, input, &RunConfig::default())
}
fn before_run_with_recovery_config<T>(
    parser: &Parser<T>,
    input: &str,
    cfg: &RunConfig,
) -> ParseResult<T>
where
    T: Clone + Send + Sync + 'static,
{
    let cfg = cfg.with_extension("recover", |mut ext| {
        ext.insert("mode".into(), Value::String("collect".into()));
        if !ext.contains_key("sync_tokens") {
            ext.insert(
                "sync_tokens".into(),
                Value::Array(vec![Value::String(";".into())]),
            );
        }
        ext
    });
    run(parser, input, &cfg)
}
fn before_write_profile_report(profile: &ParserProfile, path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let body = serde_json::to_string_pretty(&profile.to_json())?;
    fs::write(path, body)
}
fn config(bits: usize, shape: usize) -> RunConfig {
    let mut cfg = RunConfig {
        packrat: bits & 1 != 0,
        profile: bits & 2 != 0,
        require_eof: bits & 4 != 0,
        legacy_result: bits & 8 != 0,
        ..RunConfig::default()
    };
    cfg.extensions.insert(
        "spare".into(),
        json!({"utf":"β\0","n":bits}).as_object().unwrap().clone(),
    );
    let mut ext = Map::new();
    ext.insert(
        "mode".into(),
        if shape & 1 == 0 {
            json!(false)
        } else {
            json!("panic")
        },
    );
    ext.insert("notes".into(), json!(shape & 2 != 0));
    if shape & 4 != 0 {
        ext.insert(
            "sync_tokens".into(),
            match shape % 3 {
                0 => Value::Null,
                1 => json!([]),
                _ => json!(["β", ""]),
            },
        );
    }
    cfg.extensions.insert("recover".into(), ext);
    cfg
}
#[test]
fn seven_public_runners_preserve_input_sharing_config_clones_cst_and_forced_recovery() {
    let original_update = |mut ext: Map<String, Value>| {
        ext.insert("mode".into(), Value::String("collect".into()));
        if !ext.contains_key("sync_tokens") {
            ext.insert(
                "sync_tokens".into(),
                Value::Array(vec![Value::String(";".into())]),
            );
        }
        ext
    };
    assert_eq!(std::mem::size_of_val(&original_update), 0);
    assert_eq!(std::mem::size_of_val(&super::collect_extension), 0);
    assert_eq!(
        original_update(Map::new()),
        super::collect_extension(Map::new())
    );
    let parser = Parser::with_id(ParserId::from_raw(0x5f21_0001), |state| {
        let start = state.input().clone();
        let rest = start.advance(2);
        state.set_input(rest.clone());
        Reply::Ok {
            value: "β".to_string(),
            span: start.span_to(&rest),
            consumed: true,
            committed: false,
            rest,
        }
    });
    for bits in 0..16 {
        for shape in 0..8 {
            let cfg = config(bits, shape);
            let snapshot = cfg.clone();
            let source: Arc<str> = Arc::from("β\0");
            let old = before_run(&parser, &source, &cfg);
            let current = run(&parser, &source, &cfg);
            assert_eq!(format!("{old:?}"), format!("{current:?}"));
            let old = before_run_shared(&parser, source.clone(), &cfg);
            let current = run_shared(&parser, source.clone(), &cfg);
            assert_eq!(format!("{old:?}"), format!("{current:?}"));
            let old = before_run_with_cst(&parser, &source, &cfg);
            let current = run_with_cst(&parser, &source, &cfg);
            assert_eq!(format!("{old:?}"), format!("{current:?}"));
            let old = before_run_with_cst_shared(&parser, source.clone(), &cfg);
            let current = run_with_cst_shared(&parser, source.clone(), &cfg);
            assert_eq!(format!("{old:?}"), format!("{current:?}"));
            let old = before_run_with_recovery_config(&parser, &source, &cfg);
            let current = run_with_recovery_config(&parser, &source, &cfg);
            assert_eq!(format!("{old:?}"), format!("{current:?}"));
            assert_eq!(cfg, snapshot);
            let forced = super::collect_config(&cfg);
            assert_eq!(forced.extensions["recover"]["mode"], json!("collect"));
            assert_eq!(forced.extensions["spare"], cfg.extensions["spare"]);
            if cfg.extensions["recover"].contains_key("sync_tokens") {
                assert_eq!(
                    forced.extensions["recover"]["sync_tokens"],
                    cfg.extensions["recover"]["sync_tokens"]
                );
            } else {
                assert_eq!(forced.extensions["recover"]["sync_tokens"], json!([";"]));
            }
            assert_eq!(Arc::strong_count(&source), 1);
        }
    }
    assert_eq!(
        format!("{:?}", before_run_with_default(&parser, "β")),
        format!("{:?}", run_with_default(&parser, "β"))
    );
    assert_eq!(
        format!("{:?}", before_run_with_recovery(&parser, "β")),
        format!("{:?}", run_with_recovery(&parser, "β"))
    );
}
fn unique() -> String {
    format!(
        "cmr-runner-protocol-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
}
fn outcome(result: std::io::Result<()>) -> Option<(std::io::ErrorKind, Option<i32>)> {
    result.err().map(|e| (e.kind(), e.raw_os_error()))
}
#[test]
fn profile_output_preserves_bytes_parent_creation_rejection_order_and_existing_file() {
    let root = env::temp_dir().join(unique());
    fs::create_dir(&root).unwrap();
    let profile = ParserProfile {
        packrat_hits: 1,
        packrat_misses: u64::MAX,
        backtracks: 3,
        recoveries: 4,
        left_recursion_guard_hits: 5,
        memo_entries: 17,
    };
    for tail in ["profile.json", "nested/β\0", "nested/β/profile.json"] {
        let old = root.join("before").join(tail);
        let current = root.join("current").join(tail);
        let a = outcome(before_write_profile_report(&profile, &old));
        let b = outcome(write_profile_report(&profile, &current));
        assert_eq!(a, b);
        if a.is_none() {
            assert_eq!(fs::read(&old).unwrap(), fs::read(&current).unwrap());
        } else {
            assert!(!old.exists());
            assert!(!current.exists());
        }
    }
    for role in ["old-block", "new-block"] {
        fs::write(root.join(role), b"existing").unwrap();
    }
    let old = root.join("old-block/child/profile.json");
    let current = root.join("new-block/child/profile.json");
    let a = outcome(before_write_profile_report(&profile, &old));
    let b = outcome(write_profile_report(&profile, &current));
    assert!(a.is_some());
    assert_eq!(a, b);
    assert_eq!(fs::read(root.join("old-block")).unwrap(), b"existing");
    assert_eq!(fs::read(root.join("new-block")).unwrap(), b"existing");
    assert_eq!(
        outcome(before_write_profile_report(&profile, &root)),
        outcome(write_profile_report(&profile, &root))
    );
    assert_eq!(
        outcome(before_write_profile_report(&profile, Path::new(""))),
        outcome(write_profile_report(&profile, Path::new("")))
    );
    let name = unique();
    let old = PathBuf::from(format!("{name}-before.json"));
    let current = PathBuf::from(format!("{name}-current.json"));
    assert!(!old.exists() && !current.exists());
    before_write_profile_report(&profile, &old).unwrap();
    write_profile_report(&profile, &current).unwrap();
    assert_eq!(fs::read(&old).unwrap(), fs::read(&current).unwrap());
    fs::remove_file(old).unwrap();
    fs::remove_file(current).unwrap();
    fs::remove_dir_all(root).unwrap();
}
