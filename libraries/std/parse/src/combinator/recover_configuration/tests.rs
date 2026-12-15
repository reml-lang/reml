//! Compares recovery modes, tokens, numeric boundaries, and the actual state and recovery consumers with the original.
use super::super::*;
fn before_decode(run_config: &RunConfig) -> RecoverConfig {
    let mut config = RecoverConfig::default();
    let recover = match run_config.extensions.get("recover") {
        Some(ext) => ext,
        None => return config,
    };

    config.mode = recover
        .get("mode")
        .and_then(Value::as_str)
        .map(|raw| match raw.to_ascii_lowercase().as_str() {
            "collect" => RecoverMode::Collect,
            _ => RecoverMode::Off,
        })
        .unwrap_or_default();

    if let Some(tokens) = recover.get("sync_tokens") {
        match tokens {
            Value::Array(values) => {
                config.sync_tokens = values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|token| token.to_string())
                    .filter(|token| !token.is_empty())
                    .collect();
            }
            Value::String(token) if !token.is_empty() => {
                config.sync_tokens = vec![token.clone()];
            }
            _ => {}
        }
    }

    config.max_diagnostics = recover
        .get("max_diagnostics")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok());
    config.max_resync_bytes = recover
        .get("max_resync_bytes")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok());
    config.max_recoveries = recover
        .get("max_recoveries")
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok());

    config.notes = recover
        .get("notes")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    config
}
fn compare(cfg: &RunConfig) {
    let prior = format!("{cfg:?}");
    let old = before_decode(cfg);
    let current = decode_recover_config(cfg);
    assert_eq!(format!("{old:?}"), format!("{current:?}"));
    assert_eq!(old.sync_tokens.capacity(), current.sync_tokens.capacity());
    assert_eq!(format!("{cfg:?}"), prior);
}
fn insert(map: &mut Map<String, Value>, key: &str, value: &Option<Value>) {
    if let Some(value) = value {
        map.insert(key.into(), value.clone());
    }
}
#[test]
fn recovery_config_codec_preserves_fields_token_ownership_integer_conversion_and_invalid_json() {
    compare(&RunConfig::default());
    let modes = [
        None,
        Some(json!(null)),
        Some(json!("collect")),
        Some(json!("COLLECT")),
        Some(json!("Collect")),
        Some(json!(" collect ")),
        Some(json!(false)),
        Some(json!([])),
        Some(json!("collect\0")),
        Some(json!("ｃｏｌｌｅｃｔ")),
    ];
    let tokens = [
        None,
        Some(json!("")),
        Some(json!(" ")),
        Some(json!(";")),
        Some(json!("\0")),
        Some(json!([])),
        Some(json!(["", ";", false, 1, ";", "\0", " β "])),
        Some(json!(null)),
        Some(json!(["", [], {}, false])),
    ];
    let limits = [
        None,
        Some(json!(null)),
        Some(json!(0)),
        Some(json!(1)),
        Some(json!(u64::MAX)),
        Some(json!(-1)),
        Some(json!("1")),
        Some(json!(1.5)),
    ];
    let notes = [
        None,
        Some(json!(true)),
        Some(json!(false)),
        Some(json!("true")),
    ];
    let mut pairs = 0;
    for mode in &modes {
        for token in &tokens {
            for diagnostics in &limits {
                for bytes in &limits {
                    for recoveries in &limits {
                        for note in &notes {
                            let mut map = Map::new();
                            for (key, value) in [
                                ("mode", mode),
                                ("sync_tokens", token),
                                ("max_diagnostics", diagnostics),
                                ("max_resync_bytes", bytes),
                                ("max_recoveries", recoveries),
                                ("notes", note),
                            ] {
                                insert(&mut map, key, value);
                            }
                            map.insert("unknown".into(), json!({"mode":"collect"}));
                            let mut cfg = RunConfig::default();
                            cfg.extensions.insert("recover".into(), map);
                            compare(&cfg);
                            pairs += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(pairs, 184320);
    for key in [
        "max_diagnostics",
        "max_resync_bytes",
        "max_recoveries",
        "notes",
        "mode",
        "sync_tokens",
    ] {
        for value in [
            json!(true),
            json!(false),
            json!([]),
            json!({}),
            json!(0),
            json!("\0"),
        ] {
            let mut cfg = RunConfig::default();
            let mut map = Map::new();
            map.insert(key.into(), value);
            cfg.extensions.insert("recover".into(), map);
            compare(&cfg);
        }
    }
    let mut cfg = RunConfig::default();
    cfg.extensions.insert("recover".into(),json!({"mode":"COLLECT","sync_tokens":["",";",false,1,";","\0"," β "],"max_diagnostics":0,"max_resync_bytes":u64::MAX,"max_recoveries":-1,"notes":true}).as_object().unwrap().clone());
    let current = decode_recover_config(&cfg);
    assert_eq!(current.mode, RecoverMode::Collect);
    assert_eq!(current.sync_tokens, [";", ";", "\0", " β "]);
    assert_eq!(current.max_diagnostics, Some(0));
    assert_eq!(current.max_resync_bytes, usize::try_from(u64::MAX).ok());
    assert!(current.max_recoveries.is_none());
    assert!(current.notes);
    assert_eq!(
        std::any::type_name::<RecoverConfig>(),
        "reml_runtime::parse::combinator::RecoverConfig"
    );
    assert_eq!(
        std::any::type_name::<RecoverMode>(),
        "reml_runtime::parse::combinator::RecoverMode"
    );
}
#[test]
fn public_state_and_recovery_preserve_case_folding_sync_tokens_and_limits() {
    let primary = symbol(None::<Parser<()>>, "ok").map(|_| 1_i64);
    let until = symbol(None::<Parser<()>>, ";");
    let parser = primary.recover(until, 7);
    for key in ["max_diagnostics", "max_resync_bytes", "max_recoveries"] {
        for (mode, enabled) in [
            ("collect", true),
            ("COLLECT", true),
            (" collect ", false),
            ("off", false),
        ] {
            for value in [
                json!(0),
                json!(1),
                json!(u64::MAX),
                json!(-1),
                json!(false),
                json!("1"),
            ] {
                let mut cfg = RunConfig::default();
                let mut map = json!({"mode":mode,"sync_tokens":[";"],"notes":true})
                    .as_object()
                    .unwrap()
                    .clone();
                map.insert(key.into(), value.clone());
                cfg.extensions.insert("recover".into(), map);
                let state = ParseState::new("bad;tail", cfg.clone());
                let expected = before_decode(&cfg);
                assert_eq!(
                    format!("{:?}", state.recover_config),
                    format!("{expected:?}")
                );
                drop(state);
                let result = run(&parser, "bad;tail", &cfg);
                let rejects = !enabled
                    || value == json!(0)
                    || (key == "max_resync_bytes" && value == json!(1));
                if rejects {
                    assert!(
                        result.value.is_none(),
                        "key={key},mode={mode},value={value}"
                    );
                    assert!(!result.recovered);
                } else {
                    assert_eq!(result.value, Some(7), "key={key},mode={mode},value={value}");
                    assert!(result.recovered);
                    assert_eq!(result.span.unwrap().end.byte, 4);
                    let info = result.diagnostics[0].recover.as_ref().unwrap();
                    assert_eq!(info.sync.as_deref(), Some(";"));
                }
                let success = run(&parser, "ok", &cfg);
                assert_eq!(success.value, Some(1));
                assert!(!success.recovered);
                assert!(success.diagnostics.is_empty());
            }
        }
    }
}
