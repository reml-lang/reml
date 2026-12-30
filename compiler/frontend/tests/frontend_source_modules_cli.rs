//! Checks CLI source module load order, parse and header rejection, parse-only mode, and MIR execution.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::tempdir;

// `reml_runtime_core` calls the native fiber hook; link the runtime crate that provides it.
use reml_runtime as _;

fn run(dir: &Path, options: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
        .current_dir(dir)
        .args(["--no-runtime-phase", "--output", "json"])
        .args(options)
        .arg("main.reml")
        .output()
        .expect("公開frontend CLI")
}
fn write(dir: &Path, name: &str, text: &str) {
    fs::write(dir.join(name), text).unwrap();
}
fn failure(output: Output, code: &str) -> String {
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains(code), "{text}");
    text
}

#[test]
fn generic_copy_checks_ownership_across_source_modules() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module helper\npub fn duplicate<T>(value: T) -> (T, T) { (value, value) }\n\
         pub fn identity<T>(value: T) -> T { value }",
    );
    write(
        dir.path(),
        "bridge.reml",
        "module bridge\nuse package.helper as Helper\n\
         pub fn forward<T>(value: T) -> (T, T) { Helper.duplicate(value) }",
    );
    let flags = [
        "--source-module",
        "helper.reml",
        "--source-module",
        "bridge.reml",
        "--emit-mir",
        "module.mir.json",
    ];
    let imports = "module main\nuse package.helper as Helper\nuse package.bridge as Bridge\n";
    write(
        dir.path(),
        "main.reml",
        &format!(
            "{imports}fn moving(value: Permit) -> Permit {{ Helper.identity(value) }}\n\
                  fn copies() -> (i64, i64) {{ Bridge.forward(4) }}"
        ),
    );
    let accepted = run(dir.path(), &flags);
    assert!(
        accepted.status.success(),
        "{} {}",
        String::from_utf8_lossy(&accepted.stdout),
        String::from_utf8_lossy(&accepted.stderr),
    );
    std::fs::remove_file(dir.path().join("module.mir.json")).unwrap();

    write(
        dir.path(),
        "main.reml",
        &format!(
            "{imports}fn copies(value: Permit) -> (Permit, Permit) {{ Bridge.forward(value) }}"
        ),
    );
    let rejected = run(dir.path(), &flags);
    assert!(!rejected.status.success());
    let report: serde_json::Value = serde_json::from_slice(&rejected.stdout).unwrap();
    let diagnostic = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["code"] == "ownership.unique.use_after_move")
        .expect("別モジュールの多相関数での二重使用を診断する");
    assert_eq!(diagnostic["primary"]["file"], "helper.reml");
    assert!(!dir.path().join("module.mir.json").exists());
}

#[test]
fn excluded_public_member_reports_the_attribute_in_its_own_file() {
    let dir = tempdir().unwrap();
    write(dir.path(), "helper.reml", "module helper\n@cfg(feature: \"disabled\")\npub fn answer() -> Int = unknown_inside_excluded_body\n");
    for (import, body, line) in [
        ("use package.helper as Helper", "Helper.answer()", 3),
        ("use package.helper.answer as result", "0", 2),
        ("use package.helper.{answer}", "0", 2),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!("module main\n{import}\nfn main() -> int = {body}\n"),
        );
        let output = run(dir.path(), &["--source-module", "helper.reml"]);
        assert!(!output.status.success(), "{import}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
        let diagnostic = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|diagnostic| diagnostic["code"] == "language.cfg.excluded_name")
            .unwrap_or_else(|| panic!("{import}: {:?}", report["diagnostics"]));
        assert_eq!(diagnostic["primary"]["file"], "main.reml");
        assert_eq!(diagnostic["primary"]["start_line"], line);
        assert_eq!(diagnostic["secondary"][0]["span"]["file"], "helper.reml");
        assert_eq!(diagnostic["secondary"][0]["span"]["start_line"], 2);
    }
}

#[test]
fn source_modules_preserve_imports_order_seals_and_executable_mir() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module helper\npub fn answer() -> i64 { 42 }",
    );
    write(
        dir.path(),
        "other.reml",
        "module other\npub fn __reml_module_init() -> i64 { 7 }",
    );
    for (use_decl, call) in [
        ("use package.helper as helper", "helper.answer()"),
        ("use package.helper.answer as result", "result()"),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!("module main\n{use_decl}\nfn main() -> i64 {{ {call} }}"),
        );
        for names in [["helper.reml", "other.reml"], ["other.reml", "helper.reml"]] {
            let output = run(
                dir.path(),
                &[
                    "--source-module",
                    names[0],
                    "--source-module",
                    names[1],
                    "--source-label",
                    "表示😀.reml",
                    "--emit-mir",
                    "mir.json",
                ],
            );
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let bytes = fs::read(dir.path().join("mir.json")).unwrap();
            let module: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let functions = module["functions"].as_array().unwrap();
            assert!(functions.iter().any(|f| f["name"] == "root.helper.answer"));
            assert!(functions
                .iter()
                .any(|f| f["name"] == "root.other.__reml_module_init"));
            for function in functions {
                let seal =
                    reml_mir::mir_function_allocation_body_sha256(function).unwrap();
                assert_eq!(
                    function["allocation_body_sha256"].as_str(),
                    Some(seal.as_str())
                );
            }
            let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
            let result = program.run(
                "main",
                vec![],
                reml_interpreter::InterpreterOptions::default(),
            );
            assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
            assert_eq!(result.value.as_deref(), Some("42"));
        }
    }
}

#[test]
fn public_alias_keeps_private_sum_representation_sealed_across_source_modules() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "span.reml",
        include_str!(
            "../../../tests/conformance/documents/spec/1-2-types-Inference/checked_span/src/span.reml"
        ),
    );
    for (declarations, body, code) in [
        (
            "",
            "let _span: CheckedSpan = CheckedSpan.Checked(3, 2); 42",
            "language.scope.unresolved_ident",
        ),
        (
            "",
            "match Range.make(3, 10) with | Ok(span) -> span.end | Err(_) -> 1",
            "language.scope.unresolved_ident",
        ),
        (
            "",
            "match Range.make(3, 10) with | Ok((_, last)) -> last | _ -> 1",
            "type.pattern.private_representation",
        ),
        (
            "",
            "match Range.make(3, 10) with | Ok({ end }) -> end | _ -> 1",
            "type.pattern.private_representation",
        ),
        (
            "extern \"C\" { @link_name(\"unchecked\") fn unchecked() -> CheckedSpan; }",
            "42",
            "ffi.contract.private_representation",
        ),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!(
                "module main\nuse package.span as Range\nuse package.span.CheckedSpan\n{declarations}\nfn main() -> i64 {{ {body} }}"
            ),
        );
        let output = run(
            dir.path(),
            &["--source-module", "span.reml", "--emit-mir", "mir.json"],
        );
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let codes: Vec<_> = report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|entry| entry["code"].as_str())
            .collect();
        assert!(
            !output.status.success() && codes.contains(&code),
            "expected {code}: {codes:?}"
        );
        assert!(!dir.path().join("mir.json").exists());
    }
}

#[test]
fn default_arguments_use_the_definition_scope_and_reuse_evaluated_values() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        concat!(
            "module helper\nlet seed = 20\n",
            "pub fn answer(base: int, extra: int = base + seed) -> int = extra\n",
            "pub fn copy_seed<T>(value: T, other: T = value) -> T where T: Copy = other\n",
            "trait Score<T> { fn score(value: T) -> int }\n",
            "impl Score<int> for int { fn score(value: int) -> int = value * 2 }\n",
            "pub fn scored<T>(value: T, result: int = Score.score(value)) -> int where T: Score = result\n",
        ),
    );
    write(
        dir.path(),
        "main.reml",
        r#"module app
use package.helper.answer
use package.helper.copy_seed
use package.helper.scored
trait Score<T> { fn score(value: T) -> int }
impl Score<int> for int { fn score(value: int) -> int = 100 }
let seed = 2
fn start(value: int = seed) -> int {
  let _ = println("start")
  value + 20
}
fn main() -> int {
  let seed = 100
  answer(start()) + copy_seed(0) + scored(1) - 2
}
"#,
    );
    let output = run(
        dir.path(),
        &["--source-module", "helper.reml", "--emit-mir", "mir.json"],
    );
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
    assert_eq!(result.stdout, "start\n");
}

#[test]
fn default_arguments_resolve_traits_and_same_named_types_across_source_files() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "traits.reml",
        "module Traits\npub trait Score<T> { fn score(value: T) -> int }",
    );
    write(
        dir.path(),
        "first.reml",
        concat!(
            "module First\nuse package.Traits.Score\n",
            "type alias Carrier = int\npub type Number = new Carrier\n",
            "pub fn make() -> Number = Number(0)\n",
            "impl Score<Number> for Number { fn score(value: Number) -> int = 41 }\n",
        ),
    );
    write(
        dir.path(),
        "second.reml",
        "module Second\npub type Number<T> = new T\npub fn make() -> Number<int> = Number(0)",
    );
    write(
        dir.path(),
        "scores.reml",
        concat!(
            "module Scores\nuse package.Traits.Score as Scoring\n",
            "use package.Second.Number as Other\n",
            "impl Scoring<Other<int>> for Other<int> { fn score(value: Other<int>) -> int = 1 }\n",
        ),
    );
    write(
        dir.path(),
        "helper.reml",
        concat!(
            "module Helper\nuse package.Traits as Rules\n",
            "pub fn measure<T>(value: T, result: int = Rules.Score.score(value)) ",
            "-> int where T: Rules.Score = result\n",
        ),
    );
    write(
        dir.path(),
        "main.reml",
        concat!(
            "module Entry\nuse package.Helper.measure\n",
            "use package.First.Number as FirstNumber\nuse package.Second as Other\n",
            "fn main() -> int = measure(FirstNumber(0)) + measure(Other.Number(0))\n",
        ),
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "scores.reml",
            "--source-module",
            "first.reml",
            "--source-module",
            "traits.reml",
            "--source-module",
            "second.reml",
            "--source-module",
            "helper.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let mir: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let implementation = mir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| {
            function["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("root.Scores.impl__"))
        })
        .unwrap();
    assert_eq!(implementation["params"][0]["ty"], "i64");
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn destructured_parameters_are_available_in_bodies_and_source_module_defaults() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module Helper\n\
         pub fn combine((left, right): (int, int), total: int = left + right) -> int {\n\
             let add = ((x, y)) => x + y\n\
             add((left, total))\n\
         }",
    );
    write(
        dir.path(),
        "main.reml",
        "module Entry\nuse package.Helper.combine\n\
         fn main() -> int = combine((5, 18)) + combine((4, 100), total: 10)",
    );
    let output = run(
        dir.path(),
        &["--source-module", "helper.reml", "--emit-mir", "mir.json"],
    );
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn handled_defaults_bind_parameters_in_their_own_scopes() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        r#"module Helper
@effect_stage("experimental")
@effect_realm("local")
effect Offset : state { operation get : int -> int }
pub fn combine(base: int, delta: int, finish: int, value: int, total: int =
    handle perform Offset.get(1) with handler Offset {
        operation get(delta, resume) { resume(base + delta) }
        return value { value + finish }
    }
) -> int = total
"#,
    );
    write(
        dir.path(),
        "main.reml",
        r#"module Entry
use package.Helper.combine
fn main() -> int {
    if combine(40, 100, 1, 100) == 42 {
        combine(0, 0, 0, 0, total: 42)
    } else { 1 }
}
"#,
    );
    let output = run(
        dir.path(),
        &[
            "--experimental-effects",
            "--source-module",
            "helper.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let mir: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let default = mir["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["name"] == "root.Helper.combine$default$4")
        .unwrap();
    let params = default["params"]
        .as_array()
        .unwrap()
        .iter()
        .map(|param| param["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(params, ["base", "finish"]);
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn canonical_package_and_standard_origins_keep_identical_paths_distinct() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "local_list.reml",
        "module std.collections.list\npub fn singleton(value: int) -> int = value + 2",
    );
    write(
        dir.path(),
        "main.reml",
        r#"module app.main
use package.std.collections.list as Local
use std.collections.list as Standard
fn main() -> int {
    let actual = Local.singleton(40)
    if Standard.is_empty(Standard.singleton(6)) { 0 } else { actual }
}
"#,
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "local_list.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn source_reexports_keep_the_defining_function_and_initializer() {
    let dir = tempdir().unwrap();
    write(dir.path(), "helper.reml", "module Audit.Helper\npub fn identity<T>(value: T) -> T = value\npub let seed = 42\nfn hidden() -> i64 = 7");
    write(dir.path(), "facade.reml", "module Audit.Facade\npub use package.Audit.Helper.{identity as renamed}\npub use package.Audit.Helper.seed\npub use package.Audit.Helper as Contents");
    write(dir.path(), "bridge.reml", "module Audit.Bridge\npub use package.Audit.Facade.renamed as apply\npub use package.Audit.Facade.seed");
    write(dir.path(), "main.reml", "module Audit.App\nuse package.Audit.Bridge.{apply}\nuse package.Audit.Bridge.seed\nuse package.Audit.Facade.Contents as Original\nlet start = seed\nfn main() -> i64 = apply(Original.identity(start))");
    let options = [
        "--source-module",
        "bridge.reml",
        "--source-module",
        "facade.reml",
        "--source-module",
        "helper.reml",
        "--emit-mir",
        "mir.json",
    ];
    let output = run(dir.path(), &options);
    assert!(output.status.success(), "{output:?}");
    let program_data = fs::read(dir.path().join("mir.json")).unwrap();
    let wire: serde_json::Value = serde_json::from_slice(&program_data).unwrap();
    let functions = wire["functions"].as_array().unwrap();
    assert_eq!(
        functions
            .iter()
            .filter(|function| function["name"] == "root.Audit.Helper.identity")
            .count(),
        1
    );
    assert!(!functions
        .iter()
        .any(|function| function["name"] == "root.Audit.Bridge.apply"));
    let program = reml_interpreter::ExecutableMirProgram::load_json(&program_data).unwrap();
    let result = program.run("main", vec![], Default::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));

    write(
        dir.path(),
        "facade.reml",
        "module Audit.Facade\npub use package.Audit.Helper.hidden",
    );
    write(dir.path(), "bridge.reml", "module Audit.Bridge");
    write(
        dir.path(),
        "main.reml",
        "module Audit.App\nfn main() -> i64 = 42",
    );
    fs::remove_file(dir.path().join("mir.json")).unwrap();
    let rejected = run(dir.path(), &options);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stdout).contains("language.module.item_unresolved"));
    assert!(!dir.path().join("mir.json").exists());
}

#[test]
fn source_reexports_keep_builtin_and_workspace_entries_distinct() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "local_errors.reml",
        "module std.errors\npub fn ensure() -> i64 = 42",
    );
    write(
        dir.path(),
        "facade.reml",
        concat!(
            "module Audit.Facade\n",
            "pub use std.errors\n",
            "pub use std.errors.{ensure as validate}\n",
            "pub use package.std.errors.ensure as local_ensure",
        ),
    );
    let source = concat!(
        "module Audit.App\n",
        "use package.Audit.Facade as Guards\n",
        "use package.Audit.Facade.validate\n",
        "use package.Audit.Facade.{errors.{ensure as check}}\n",
        "fn main() -> i64 {\n",
        "  let _ = Guards.errors.ensure(true, () => \"error\")\n",
        "  let _ = validate(true, () => \"error\")\n",
        "  let _ = check(true, () => \"error\")\n",
        "  Guards.local_ensure()\n",
        "}",
    );
    write(dir.path(), "main.reml", source);
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "facade.reml",
            "--source-module",
            "local_errors.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let wire: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("mir.json")).unwrap()).unwrap();
    let main = wire["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["name"] == "main")
        .unwrap();
    let builtin_id = reml_api_ids::StdApiId::from_canonical_path("std.errors.ensure").0;
    let expressions = main["exprs"].as_array().unwrap();
    for call in ["Guards.errors.ensure(", "validate(true", "check(true"] {
        let start = source.find(call).unwrap() as u64;
        assert!(
            expressions
                .iter()
                .any(|expr| { expr["span"]["start"] == start && expr["std_api_id"] == builtin_id }),
            "{call}: {expressions:?}"
        );
    }
    assert!(main["exprs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|expr| expr["kind"]["ident"]["name"] == "root.std.errors.ensure"));
}

#[test]
fn source_reexports_keep_nominal_type_identity() {
    let dir = tempdir().unwrap();
    write(dir.path(), "helper.reml", "module Audit.Helper\npub type Token = new i64\ntype Hidden = new i64\npub fn original(value: Token) -> Token = value");
    write(
        dir.path(),
        "facade.reml",
        "module Audit.Facade\npub use package.Audit.Helper.Token as Ticket",
    );
    write(dir.path(), "main.reml", "module Audit.App\nuse package.Audit.Facade.Ticket as LocalTicket\nuse package.Audit.Helper.{original}\nfn preserve(value: LocalTicket) -> LocalTicket = original(value)\nfn main() -> i64 { let _ = preserve(LocalTicket(42)); 42 }");
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "facade.reml",
            "--source-module",
            "helper.reml",
            "--emit-typed-ast",
            "typed.json",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let typed: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("typed.json")).unwrap()).unwrap();
    let signature = typed["module"]["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["name"] == "preserve")
        .unwrap();
    assert_eq!(signature["params"][0]["ty"], "Audit.Helper.Token");
    assert_eq!(signature["return_type"], "Audit.Helper.Token");
    let wire: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("mir.json")).unwrap()).unwrap();
    let function = wire["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["name"] == "root.Audit.App.preserve")
        .unwrap();
    assert_eq!(function["params"][0]["ty"], "i64");
    assert_eq!(function["return_type"], "i64");
    write(
        dir.path(),
        "main.reml",
        concat!(
            "module Audit.App\nuse package.Audit.Helper as Owner\ntype Hidden = new int\n",
            "fn leak(value: Owner.Hidden) -> Hidden = value\n",
            "fn main() -> int { let _ = package.Audit.Helper.Hidden(0); 42 }",
        ),
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "helper.reml",
            "--emit-mir",
            "hidden.json",
        ],
    );
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("language.module.item_unresolved"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("type.unresolved_ident"));
    assert!(!dir.path().join("hidden.json").exists());
}

#[test]
fn reexported_types_and_trait_signatures_keep_the_defining_modules_length() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "origin.reml",
        "module origin\ncomptime let COUNT = 2\npub comptime let WIDTH = COUNT\n\
         pub type alias Pair = int[COUNT]\n\
         pub trait Measure<T> { fn measure(value: int[COUNT]) -> int; }",
    );
    write(
        dir.path(),
        "facade.reml",
        "module facade\npub use package.origin.Pair\npub use package.origin.Measure\n\
         pub use package.origin.WIDTH",
    );
    write(
        dir.path(),
        "main.reml",
        "module main\nuse package.facade as Facade\n\
         use package.facade.Pair\nuse package.facade.Measure\n\
         comptime let COUNT = 3\n\
         impl Measure<[int; 2]> for [int; 2] {\n\
           fn measure(value: [int; 2]) -> int = value[1]\n\
         }\n\
         fn main() -> int {\n\
           let pair: Pair = [40, 42]\n\
           let row: [int; Facade.WIDTH] = pair\n\
           Measure.measure(row)\n\
         }",
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "origin.reml",
            "--source-module",
            "facade.reml",
        ],
    );
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn source_reexport_propagates_inferred_effects_through_a_public_caller() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module Audit.Helper\npub fn answer() -> i64 { let _ = println(\"origin\"); 42 }",
    );
    write(
        dir.path(),
        "facade.reml",
        "module Audit.Facade\npub use package.Audit.Helper.answer as inner",
    );
    write(
        dir.path(),
        "bridge.reml",
        "module Audit.Bridge\nuse package.Audit.Facade.inner\npub fn relay() -> i64 = inner()",
    );
    write(
        dir.path(),
        "main.reml",
        "module Audit.App\nuse package.Audit.Bridge.relay\n@pure\nfn main() -> i64 = relay()",
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "bridge.reml",
            "--source-module",
            "facade.reml",
            "--source-module",
            "helper.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(!output.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        payload["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["code"] == "effects.purity.violated"
                    && diagnostic["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("pure"))
            }),
        "{:?}",
        payload["diagnostics"]
    );
    assert!(!dir.path().join("mir.json").exists());
}

#[test]
fn source_factory_generalizes_once_through_a_reexport_and_tracks_the_invocation() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "factory.reml",
        "module Audit.Factory\npub fn make<T>() -> fn(T) -> T !{} = value => { let _ = println(\"called\"); value }",
    );
    write(
        dir.path(),
        "facade.reml",
        "module Audit.Facade\npub use package.Audit.Factory.make as create",
    );
    for (name, import, call) in [
        ("named", "use package.Audit.Facade.create", "create()"),
        ("namespace", "use package.Audit.Facade as F", "F.create()"),
    ] {
        for (effect, accepted) in [("io", true), ("", false)] {
            write(
                dir.path(),
                "main.reml",
                &format!(
                    "module Audit.App\n{import}\nfn main() -> i64 !{{{effect}}} {{\n    let id = {call}\n    let number = id(40)\n    if id(true) then number + 2 else 0\n}}"
                ),
            );
            let mir_name = format!("{name}-{accepted}.json");
            let output = run(
                dir.path(),
                &[
                    "--source-module",
                    "facade.reml",
                    "--source-module",
                    "factory.reml",
                    "--emit-mir",
                    &mir_name,
                ],
            );
            let payload: serde_json::Value =
                serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
                    panic!(
                        "{import}: {error}: {}",
                        String::from_utf8_lossy(&output.stderr)
                    )
                });
            assert_eq!(
                output.status.success(),
                accepted,
                "{import}: {:?}",
                payload["diagnostics"]
            );
            if accepted {
                let bytes = fs::read(dir.path().join(&mir_name)).unwrap();
                let program = reml_interpreter::ExecutableMirProgram::load_json(&bytes).unwrap();
                let result = program.run(
                    "main",
                    vec![],
                    reml_interpreter::InterpreterOptions::default(),
                );
                assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
                assert_eq!(result.value.as_deref(), Some("42"));
            } else {
                assert!(
                    payload["diagnostics"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|diagnostic| diagnostic["code"] == "effects.contract.mismatch"),
                    "{:?}",
                    payload["diagnostics"]
                );
                assert!(!dir.path().join(mir_name).exists());
            }
        }
    }
}

#[test]
fn source_factory_propagates_effects_through_a_forwarding_definition() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "factory.reml",
        "module Audit.Factory\npub fn make() -> fn(i64) -> i64 !{} = value => { let _ = println(\"called\"); value }",
    );
    write(
        dir.path(),
        "forward.reml",
        "module Audit.Forward\nuse package.Audit.Factory.make\npub fn forward() -> fn(i64) -> i64 !{} = make()",
    );
    for (bound, invokes, accepted) in [("", false, true), ("io", true, true), ("", true, false)] {
        let body = if invokes {
            "forward()(42)"
        } else {
            "let _ = forward(); 42"
        };
        write(dir.path(), "main.reml", &format!(
            "module Audit.App\nuse package.Audit.Forward.forward\nfn main() -> i64 !{{{bound}}} {{ {body} }}"
        ));
        let output = run(
            dir.path(),
            &[
                "--source-module",
                "forward.reml",
                "--source-module",
                "factory.reml",
            ],
        );
        let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            output.status.success(),
            accepted,
            "{:?}",
            payload["diagnostics"]
        );
        if !accepted {
            assert!(
                payload["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|diagnostic| diagnostic["code"] == "effects.contract.mismatch"),
                "{:?}",
                payload["diagnostics"]
            );
        }
    }
}

#[test]
fn source_factory_keeps_effectful_generators_monomorphic() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "factory.reml",
        "module Audit.Factory\npub fn make<T>() -> fn(T) -> T !{io} { let _ = println(\"creating\"); value => value }",
    );
    write(
        dir.path(),
        "main.reml",
        "module Audit.App\nuse package.Audit.Factory.make\nfn main() -> i64 !{io} { let id = make(); let _ = id(40); let _ = id(true); 42 }",
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "factory.reml",
            "--emit-mir",
            "rejected.json",
        ],
    );
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(!output.status.success());
    assert!(
        payload["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| diagnostic["code"] == "type.mismatch"),
        "{:?}",
        payload["diagnostics"]
    );
    assert!(!dir.path().join("rejected.json").exists());
}

#[test]
fn source_factory_propagates_unknown_effects_and_release_warnings() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "factory.reml",
        r#"module Audit.Factory
pub fn opaque(source: fn(i64) -> i64) -> fn(i64) -> i64 !{} = value => source(value)
pub fn checked() -> fn(i64) -> i64 !{} = value => Option.expect(Some(value), "missing")"#,
    );
    for (body, effects, code, status) in [
        (
            "let callback = opaque(value => { let _ = println(\"called\"); value }); callback(42)",
            "io",
            "effects.contract.unproven",
            1,
        ),
        (
            "checked()(42)",
            "panic",
            "effects.lint.expect_in_release",
            2,
        ),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!(
                "module Audit.App\nuse package.Audit.Factory.{{opaque, checked}}\nfn main() -> i64 !{{{effects}}} {{ {body} }}"
            ),
        );
        let output = run(
            dir.path(),
            &[
                "--source-module",
                "factory.reml",
                "--build-profile",
                "release",
            ],
        );
        let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            output.status.code(),
            Some(status),
            "{:?}",
            payload["diagnostics"]
        );
        assert!(
            payload["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| diagnostic["code"] == code),
            "{:?}",
            payload["diagnostics"]
        );
    }
}

#[test]
fn super_imports_use_the_declared_module_parents() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "different_filename.reml",
        "module Audit.Helper\npub fn answer() -> i64 = 42",
    );
    write(
        dir.path(),
        "root_helper.reml",
        "module root.Audit.Helper\npub fn answer() -> i64 = 101",
    );
    for (module, import, allowed) in [
        ("module Audit.App\n", "package.Audit.Helper", true),
        ("module Audit.App\n", "super.Helper", true),
        ("module Audit.Deep.App\n", "super.super.Helper", true),
        ("module root.Audit.App\n", "super.Helper", true),
        ("module root.Audit.App\n", "package.root.Audit.Helper", true),
        ("module Audit.App\n", "super.super.Audit.Helper", false),
        ("module App\n", "super.Audit.Helper", false),
        ("", "super.Audit.Helper", false),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!("{module}use {import} as H\nfn main() -> i64 = H.answer()"),
        );
        let mir_path = dir.path().join("mir.json");
        if mir_path.exists() {
            fs::remove_file(&mir_path).unwrap();
        }
        let mut options = vec!["--emit-mir", "mir.json"];
        if !module.is_empty() {
            options.extend([
                "--source-module",
                "different_filename.reml",
                "--source-module",
                "root_helper.reml",
            ]);
        }
        let output = run(dir.path(), &options);
        assert_eq!(
            output.status.success(),
            allowed,
            "{module}{import}: {output:?}"
        );
        if allowed {
            let program =
                reml_interpreter::ExecutableMirProgram::load_json(&fs::read(&mir_path).unwrap())
                    .unwrap();
            let outcome = program.run("main", vec![], Default::default());
            assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
            let expected = if module.starts_with("module root.") {
                "101"
            } else {
                "42"
            };
            assert_eq!(outcome.value.as_deref(), Some(expected));
        } else {
            let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(payload["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| { diagnostic["code"] == "language.use.invalid_super" }));
            assert!(!mir_path.exists());
        }
    }
}

#[test]
fn grouped_imports_are_checked_even_if_unused() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module Audit.Helper\npub fn answer() -> i64 = 42\nfn hidden() -> i64 = 7\npub let scalar = 42",
    );
    for (import, expected_code) in [
        ("package.Audit.Helper.{answer}", None),
        ("package.Audit.Helper.{answer as result}", None),
        ("package.Audit.Helper.{scalar}", None),
        ("std.collections.list.{push_back}", None),
        ("package.Audit.Helper.{}", Some("language.use.empty_group")),
        (
            "package.Audit.Helper.{*}",
            Some("language.use.glob_unsupported"),
        ),
        (
            "package.Audit.Helper.{answer.{leaf}}",
            Some("language.module.item_unresolved"),
        ),
        (
            "package.Audit.Helper.{missing}",
            Some("language.module.item_unresolved"),
        ),
        (
            "package.Audit.Helper.{hidden}",
            Some("language.module.item_unresolved"),
        ),
        (
            "package.Audit.Helper.{answer.{}}",
            Some("language.use.empty_group"),
        ),
    ] {
        write(
            dir.path(),
            "main.reml",
            &format!("module Audit.App\nuse {import}\nfn main() -> i64 = 42"),
        );
        let mir_path = dir.path().join("mir.json");
        if mir_path.exists() {
            fs::remove_file(&mir_path).unwrap();
        }
        let output = run(
            dir.path(),
            &["--source-module", "helper.reml", "--emit-mir", "mir.json"],
        );
        assert_eq!(
            output.status.success(),
            expected_code.is_none(),
            "{import}: {output:?}"
        );
        assert_eq!(mir_path.is_file(), expected_code.is_none());
        if let Some(expected_code) = expected_code {
            let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(payload["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| {
                    diagnostic["code"] == expected_code && diagnostic["location"]["line"] == 2
                }));
        }
    }
}

#[test]
fn grouped_import_errors_point_to_the_importing_source() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "main.reml",
        "module Audit.App\nfn main() -> int = 42",
    );
    write(
        dir.path(),
        "helper.reml",
        "module Audit.Helper\npub fn item() -> int = 0",
    );
    write(
        dir.path(),
        "secondary.reml",
        "module Audit.Secondary\nuse package.Audit.Helper.{missing}\npub fn entry() = 0",
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "helper.reml",
            "--source-module",
            "secondary.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(!dir.path().join("mir.json").exists());
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostic = payload["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|diagnostic| diagnostic["code"] == "language.module.item_unresolved")
        .expect("未使用の導入項目を検査する");
    assert_eq!(diagnostic["location"]["file"], "secondary.reml");
    assert_eq!(diagnostic["location"]["line"], 2);
}

#[test]
fn grouped_static_imports_work_in_a_public_function_of_another_module() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module Audit.Helper\npub fn answer() -> i64 = 42",
    );
    write(
        dir.path(),
        "wrapper.reml",
        "module Audit.Wrapper\nuse package.Audit.Helper.{answer as imported}\npub fn answer() -> i64 = imported()",
    );
    write(
        dir.path(),
        "main.reml",
        "module Audit.App\nuse package.Audit.Wrapper.{answer}\nfn main() -> i64 = answer()",
    );
    let output = run(
        dir.path(),
        &[
            "--source-module",
            "wrapper.reml",
            "--source-module",
            "helper.reml",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    let program = reml_interpreter::ExecutableMirProgram::load_json(
        &fs::read(dir.path().join("mir.json")).unwrap(),
    )
    .unwrap();
    let outcome = program.run("main", vec![], Default::default());
    assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
    assert_eq!(outcome.value.as_deref(), Some("42"));
}

#[test]
fn imported_generic_signature_binds_associated_type_from_selected_impl() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        r#"module Helper
pub fn preview<C>(builder: C) -> Option<via(Collector<int, int> for C)::Error>
where C: Collector<int, int> { None }
"#,
    );
    let main = r#"module Main
use package.Helper.preview
type LocalCollector = new string
impl Collector<int, int> for LocalCollector {
  type Error = CollectError
  fn create() -> LocalCollector = LocalCollector("")
  fn with_capacity(capacity: int) -> LocalCollector !{mem} = LocalCollector("")
  fn reserve(self: LocalCollector, additional: int) -> Result<Unit, CollectError> !{write, mem} = Ok(())
  fn push(self: LocalCollector, value: int) -> Result<Unit, CollectError> !{write} = Ok(())
  fn finish(self: LocalCollector) -> int = 42
  fn into_inner(self: LocalCollector) -> int = 42
}
fn main() -> int {
  let result: Option<CollectError> = preview(LocalCollector(""))
  42
}
"#;
    let options = ["--source-module", "helper.reml", "--emit-mir", "mir.json"];
    write(dir.path(), "main.reml", main);
    let output = run(dir.path(), &options);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    write(
        dir.path(),
        "main.reml",
        &main.replace("Option<CollectError>", "Option<Str>"),
    );
    let rejected = run(dir.path(), &options);
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stdout).contains("type.mismatch")
            || String::from_utf8_lossy(&rejected.stderr).contains("type.mismatch"),
        "{rejected:?}"
    );
}

#[test]
fn source_failure_keeps_input_order_and_precedes_trait_lock_read() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "main.reml",
        "module main\nfn main() -> i64 { 42 }",
    );
    write(
        dir.path(),
        "bad.reml",
        "module bad\npub fn broken() -> i64 {",
    );
    for flag in [false, true] {
        let mut options = vec![
            "--source-module",
            "bad.reml",
            "--source-module",
            "absent.reml",
            "--trait-lock",
            "absent-lock.json",
        ];
        if flag {
            options.push("--emit-diagnostics");
        }
        let text = failure(
            run(dir.path(), &options),
            "language.module.parse_failed: bad.reml",
        );
        assert!(!text.contains("absent.reml") && !text.contains("absent-lock.json"));
    }
    let text = failure(
        run(
            dir.path(),
            &[
                "--source-module",
                "absent.reml",
                "--source-module",
                "bad.reml",
            ],
        ),
        "NotFound",
    );
    assert!(!text.contains("language.module.parse_failed"));
}

#[test]
fn warnings_in_source_modules_point_to_the_defining_file() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "main.reml",
        "module main\nfn main() -> i64 { 42 }",
    );
    write(
        dir.path(),
        "helper.reml",
        "module helper\n// \u{202E}\npub let value = 1",
    );

    let output = run(
        dir.path(),
        &["--source-module", "helper.reml", "--emit-mir", "mir.json"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(dir.path().join("mir.json").is_file());
    let payload: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let diagnostics = payload["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["code"], "unicode.bidi_control");
    assert_eq!(diagnostics[0]["severity"], "warning");
    assert_eq!(diagnostics[0]["location"]["file"], "helper.reml");
    assert_eq!(diagnostics[0]["location"]["line"], 2);
}

#[test]
fn source_modules_attribute_initializers_to_the_defining_file() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "main.reml",
        "module Main\nuse package.Helper.value\nlet result = value\nfn main() -> i64 { result }",
    );
    write(
        dir.path(),
        "helper.reml",
        "module Helper\npub let value = 42",
    );
    let result = run(
        dir.path(),
        &["--source-module", "helper.reml", "--emit-mir", "mir.json"],
    );
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = fs::read(dir.path().join("mir.json")).unwrap();
    let module: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let bindings = module["module_bindings"].as_array().unwrap();
    assert_eq!(bindings[0]["name"], "root.Helper.value");
    assert_eq!(bindings[1]["name"], "root.Main.result");
    let debug = &module["debug"];
    let initializer = debug["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|function| function["name"] == bindings[0]["function"])
        .unwrap();
    let file = debug["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|source| source["id"] == initializer["source"]["fileId"])
        .unwrap();
    assert!(std::path::Path::new(file["path"].as_str().unwrap()).ends_with("helper.reml"));
}

#[test]
fn source_header_is_required_even_in_parse_only() {
    let dir = tempdir().unwrap();
    write(dir.path(), "main.reml", "fn main() -> i64 { 42 }");
    write(
        dir.path(),
        "headerless.reml",
        "pub fn answer() -> i64 { 42 }",
    );
    for options in [
        vec!["--source-module", "headerless.reml"],
        vec!["--emit-diagnostics", "--source-module", "headerless.reml"],
    ] {
        failure(
            run(dir.path(), &options),
            "language.module.header_missing: headerless.reml の先頭で `module app.math`",
        );
    }
}

#[test]
fn parse_only_validates_additional_modules_and_skips_trait_lock_and_mir() {
    let dir = tempdir().unwrap();
    write(dir.path(), "main.reml", "fn main() -> i64 { 42 }");
    write(
        dir.path(),
        "helper.reml",
        "module helper\npub fn answer() -> i64 { 42 }",
    );
    let output = run(
        dir.path(),
        &[
            "--emit-diagnostics",
            "--source-module",
            "helper.reml",
            "--trait-lock",
            "absent-lock.json",
            "--emit-mir",
            "mir.json",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!dir.path().join("mir.json").exists());
    assert!(serde_json::from_slice::<serde_json::Value>(&output.stdout).is_ok());
}

#[test]
fn duplicate_modules_and_missing_entry_header_still_fail_closed() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "main.reml",
        "module main\nfn main() -> i64 { 42 }",
    );
    write(
        dir.path(),
        "helper.reml",
        "module helper\npub fn answer() -> i64 { 42 }",
    );
    failure(
        run(
            dir.path(),
            &[
                "--source-module",
                "helper.reml",
                "--source-module",
                "helper.reml",
            ],
        ),
        "helper",
    );
    write(dir.path(), "main.reml", "fn main() -> i64 { 42 }");
    failure(
        run(dir.path(), &["--source-module", "helper.reml"]),
        "language.module.entry_header_missing: main.reml の先頭で `module app.math`",
    );
}

/// 保存した検査結果は、次のプロセスでも使え、使わないときと同じ MIR と診断になる。
#[test]
fn stored_reports_are_reused_by_the_next_process() {
    let dir = tempdir().unwrap();
    write(
        dir.path(),
        "helper.reml",
        "module helper\nuse std.encode.data.{Decode, Encode}\n\
         @derive(Encode, Decode)\npub type Level = | Debug | Info\n\
         pub fn first() -> Level { Level.Debug }",
    );
    let valid = "module main\nuse package.helper as Helper\nuse std.encode.toml as Toml\n\
        type Config = { level: Helper.Level, tags: List<string> }\n\
        fn read(text: string) -> Result<Config, DecodeError> = Toml.from_toml_strict(text)\n\
        fn main() -> i64 { match read(\"\") with | .Ok(_) -> 1 | .Err(_) -> 0 }";
    let invalid = valid.replace("-> 0 }", "-> true }");
    for (source, succeeds) in [(valid, true), (&invalid, false)] {
        write(dir.path(), "main.reml", source);
        let check = |options: &[&str]| {
            let output = Command::new(env!("CARGO_BIN_EXE_reml_frontend"))
                .current_dir(dir.path())
                .env("REML_INCREMENTAL_CACHE_STATS", "1")
                .args(["--no-runtime-phase", "--output", "json"])
                .args(["--source-module", "helper.reml", "--emit-mir", "mir.json"])
                .args(options)
                .arg("main.reml")
                .output()
                .unwrap();
            assert_eq!(output.status.success(), succeeds, "{output:?}");
            let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            let diagnostics = report["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| (item["code"].clone(), item["message"].clone(), item["primary"].clone()))
                .collect::<Vec<_>>();
            let mir = fs::read_to_string(dir.path().join("mir.json")).ok();
            let _ = fs::remove_file(dir.path().join("mir.json"));
            assert_eq!((mir.is_some(), diagnostics.is_empty()), (succeeds, succeeds));
            ((diagnostics, mir), String::from_utf8(output.stderr).unwrap())
        };
        let cached = ["--incremental-cache-dir", "cache"];
        let (direct, _) = check(&[]);
        let (first, stored) = check(&cached);
        let (second, reused) = check(&cached);
        assert!(direct == first && first == second);
        assert!(stored.contains("[INCCACHE] modules="), "{stored}");
        let lines = reused.lines().filter(|line| line.starts_with("[INCCACHE]"));
        assert!(lines.clone().count() >= 2, "{reused}");
        for line in lines {
            assert!(line.ends_with("miss=0 corrupt=0"), "{reused}");
        }
    }
}

/// 保存先を指定しなければ `REML_CACHE_DIR` か利用者のフォルダに保存し、空の値なら保存しない。
#[test]
fn checked_modules_are_stored_in_the_default_cache_root() {
    let dir = tempdir().unwrap();
    write(dir.path(), "main.reml", "module main\nuse std.math.linear as linear\nfn main() -> i64 { 0 }");
    let check = |variable: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_reml_frontend"));
        command
            .current_dir(dir.path())
            .env_remove("REML_CACHE_DIR")
            .env("HOME", dir.path().join("home"))
            .env("USERPROFILE", dir.path().join("home"))
            .args(["--no-runtime-phase", "--output", "json", "main.reml"]);
        if let Some(value) = variable {
            command.env("REML_CACHE_DIR", value);
        }
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
    };
    let stored = |root: &str| dir.path().join(root).join("incremental/frontend/modules/v1").is_dir();
    check(Some(""));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    check(Some("named"));
    assert!(stored("named") && !dir.path().join("home").exists());
    check(None);
    assert!(stored("home/.reml/cache"));
}
