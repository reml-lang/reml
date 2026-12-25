use std::process::Command;

#[test]
fn public_parse_limits_resolve_sources_and_report_configuration_errors() {
    let temp = tempfile::tempdir().expect("parser limit workspace");
    let source = temp.path().join("parse-limits.reml");
    std::fs::write(
        &source,
        r#"use std.parse as Parse

fn main() -> int {
  let parser = Parse.string("é")
  let compat = Parse.run_config.builder().with_extension("limits.max_input_bytes", 1).finish()
  let negative = Parse.run_config.builder().with_extension("limits.max_input_bytes", -1).finish()
  let two = Parse.parse_limits.new(2, 64, 64, 64, 64)
  let zero = Parse.parse_limits.new(0, 64, 64, 64, 64)
  let no_backtracks = Parse.parse_limits.new(2, 64, 0, 64, 64)
  let negative_typed = Parse.parse_limits.new(2, 64, -1, 64, 64)
  let typed = Parse.run_config.with_limits(compat, two)
  let omitted = Parse.run_config.with_limits(compat, Parse.parse_limits.default())
  let cap = Parse.run_config.with_limits(compat, Parse.parse_limits.new(1000000000, 64, 64, 64, 64))
  println(Parse.diagnostics_first_message(Parse.run(parser, "é", omitted)))
  println(Parse.diagnostics_first_message(Parse.run(parser, "é", negative)))
  println(Parse.diagnostics_first_message(Parse.parse_all(parser, "é", negative_typed)))
  println(Parse.diagnostics_first_message(Parse.parse_all(parser, "é", zero)))
  let choice = Parse.or(Parse.string("x"), parser)
  println(Parse.diagnostics_first_message(Parse.parse_all(choice, "é", no_backtracks)))
  println(Parse.observe(parser, "é", cap))
  match (Parse.run(parser, "é", typed).value, Parse.parse_all(Parse.eof(), "", zero).value) {
  | (Some("é"), Some(_)) -> 42
  | _ -> 7
  }
}
"#,
    )
    .expect("write parser limit fixture");
    let engines: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    let mut baseline = None;
    for engine in engines {
        let outcome = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, source.to_str().unwrap()])
            .output()
            .expect("run parser limit fixture");
        let output = String::from_utf8(outcome.stdout).expect("UTF-8 parser diagnostics");
        assert_eq!(
            outcome.status.code(),
            Some(42),
            "{engine}: {output}\n{}",
            String::from_utf8_lossy(&outcome.stderr)
        );
        let mut lines = output.lines();
        let diagnostics = lines.by_ref().take(5).collect::<Vec<_>>();
        for (line, expected) in diagnostics.iter().zip([
            "max_input_bytes used 2, effective limit 1 (compatibility setting)",
            "max_input_bytes must be a nonnegative integer (compatibility setting supplied -1)",
            "max_backtracks must be a nonnegative integer (ParseLimits supplied -1)",
            "max_input_bytes used 2, effective limit 0 (ParseLimits)",
            "max_backtracks used 1, effective limit 0 (ParseLimits)",
        ]) {
            assert!(line.contains(expected), "{engine}: {line}");
        }
        let observation: serde_json::Value =
            serde_json::from_str(lines.next().expect("observation JSON")).unwrap();
        let input = &observation["limits"]["max_input_bytes"];
        assert_eq!(input["compatibility"], 1);
        assert_eq!(input["typed"], 1_000_000_000);
        assert_eq!(input["selected_source"], "typed");
        assert_eq!(input["source"], "engine_ceiling");
        assert_eq!(input["effective"], input["engine_ceiling"]);
        if let Some(baseline) = baseline.as_ref() {
            assert_eq!(&diagnostics, baseline, "{engine}");
        } else {
            baseline = Some(
                diagnostics
                    .iter()
                    .map(|line| (*line).to_owned())
                    .collect::<Vec<_>>(),
            );
        }
    }
}

#[test]
fn portable_runner_defaults_and_explicit_limits_have_the_same_public_semantics() {
    let temp = tempfile::tempdir().expect("portable parse default workspace");
    let source = temp.path().join("portable-parse-default.reml");
    std::fs::write(
        &source,
        r#"use std.parse as Parse

fn main() -> int {
  let parser = Parse.string("é")
  let defaulted = Parse.parse_all(parser, "é")
  let explicit = Parse.parse_all(parser, "é", ParseLimits.default())
  let trailing = Parse.parse_all(parser, "é!")
  let limited = Parse.parse_prefix(parser, "é!", Parse.parse_limits.new(1, 32, 32, 32, 32))
  let prefix = Parse.parse_prefix(parser, "é!")
  match (defaulted.value, explicit.value, trailing.value, limited.result.value, limited.rest, prefix.result.value, prefix.rest) {
  | (Some("é"), Some("é"), Option.None, Option.None, Option.None, Some("é"), Some(_)) -> 42
  | _ -> 7
  }
}
"#,
    )
    .expect("write portable parse default source");

    let engines: &[&str] = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["mir", "aot"]
    } else {
        &["mir"]
    };
    for engine in engines {
        let outcome = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", engine, source.to_str().unwrap()])
            .output()
            .expect("run portable parse default fixture");
        assert_eq!(
            outcome.status.code(),
            Some(42),
            "{engine}: stdout={} stderr={}",
            String::from_utf8_lossy(&outcome.stdout),
            String::from_utf8_lossy(&outcome.stderr),
        );
    }
}
