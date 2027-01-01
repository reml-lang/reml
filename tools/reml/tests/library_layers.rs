//! 標準ライブラリの層の名前を、起点、変数、自分のパッケージのモジュールとして使い分けられることを確かめる。

use std::path::Path;
use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .arg("run")
        .args(arguments)
        .output()
        .expect("Reml のプログラムを実行する")
}

#[test]
fn package_modules_named_after_layers_stay_separate_from_the_libraries() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library_layers");
    for engine in ["mir", "aot"] {
        let output = run(&["--engine", engine, project.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(
            output.stdout, b"42\nempty\n4 10 10\n7\n",
            "{engine}: {output:?}"
        );
    }
}

#[test]
fn moved_modules_are_rejected_with_their_new_names() {
    const OLD: &str = "std.interop.c.pointer";
    let main = "fn main() -> int = 0";
    for (source, new) in [
        (format!("use {OLD} as C\n{main}"), "base.intrinsics"),
        (format!("use {OLD}\n{main}"), "base.intrinsics"),
        (
            format!("use {OLD}.{{null, hold}}\n{main}"),
            "base.intrinsics",
        ),
        (
            format!("use std.interop.c.{{pointer as C}}\n{main}"),
            "std.c",
        ),
        (format!("use {OLD}.Held\n{main}"), "base.intrinsics.Held"),
        (
            format!("fn f(a: CPtr<{OLD}.Held<int>>) -> int = 0\n{main}"),
            "base.intrinsics.Held",
        ),
        (
            "fn main() -> int = { let _ = std.interop.c.pointer.is_null(None); 0 }".into(),
            "base.intrinsics",
        ),
        (format!("use std.system.cli as Cli\n{main}"), "std.cli"),
        (
            "fn main() -> int = { let _ = std.system.cli.flag(\"v\", \"\"); 0 }".into(),
            "std.cli",
        ),
        (
            format!("use std.concurrency.atomic as Atomic\n{main}"),
            "base.intrinsics.atomic",
        ),
        (
            format!("use std.concurrency.atomic.MemoryOrder\n{main}"),
            "base.intrinsics.atomic.MemoryOrder",
        ),
        (
            format!("use std.math.{{abs, checked}}\n{main}"),
            "base.intrinsics.checked",
        ),
        (
            "fn main() -> int = { let _ = std.math.wrapping.add(1, 2); 0 }".into(),
            "base.intrinsics.wrapping",
        ),
        (
            "use std.math as Math\nfn main() -> int = { let _ = Math.checked.add(1, 2); 0 }".into(),
            "base.intrinsics.checked.add",
        ),
        (
            format!("use std.collections.map as Map\n{main}"),
            "base.builtin.map",
        ),
        (
            format!("use std.collections.list.{{push_back}}\n{main}"),
            "base.builtin.list.push_back",
        ),
        (
            "use std.collections.iter as Iter\nfn main() -> int = { let _ = Iter.empty(); 0 }"
                .into(),
            "base.builtin.iter.empty",
        ),
        (
            format!("use std.errors.{{option, ensure}}\n{main}"),
            "base.builtin.option",
        ),
        (
            format!("use std.math.checked.clamp\n{main}"),
            "std.math.checked_clamp",
        ),
        (format!("use std.encode.csv as Csv\n{main}"), "std.io.csv"),
        (format!("use std.system.env as Env\n{main}"), "std.os.env"),
        (
            format!("use std.system.terminal.{{size}}\n{main}"),
            "std.os.terminal",
        ),
        (
            format!("use std.platform.system.env as Env\n{main}"),
            "std.os.env",
        ),
        (
            "fn main() -> int = { let _ = std.platform.system.env.get_env(\"A\"); 0 }".into(),
            "std.os.env",
        ),
        (
            format!("use std.platform.system.env.{{set_env}}\n{main}"),
            "std.os.env",
        ),
        (
            format!("use std.path.{{exists}}\n{main}"),
            "std.io.fs.exists",
        ),
        (
            "use std.path as Path\nfn main() -> int = { let _ = Path.is_safe_symlink(1); 0 }"
                .into(),
            "std.io.fs.is_safe_symlink",
        ),
        (
            "use std.encode.json as Json\nfn main() -> int = { let _ = Json.read(1, 2); 0 }".into(),
            "std.io.json.read",
        ),
        (
            "use std.encode.json as Json\nfn main() -> int = { let _ = Json.write(1, 2, 3); 0 }"
                .into(),
            "std.io.json.write",
        ),
        (
            "use std.encode.binary as Binary\nfn main() -> int = { let _ = Binary.read(1, 2); 0 }"
                .into(),
            "std.io.binary.read",
        ),
        (
            "fn main() -> int = { let _ = std.encode.binary.write(1, 2, 3); 0 }".into(),
            "std.io.binary.write",
        ),
        (
            "use std.identity.uuid as Uuid\nfn main() -> int = { let _ = Uuid.v4(); 0 }".into(),
            "std.random.uuid.v4",
        ),
        (
            format!("use std.identity.uuid.{{v7}}\n{main}"),
            "std.random.uuid.v7",
        ),
        (
            format!("use std.interop.c.string.CString\n{main}"),
            "std.c.string.CString",
        ),
        (format!("use std.interop.ffi as Ffi\n{main}"), "std.c.ffi"),
        (
            "fn main() -> int = { let _ = std.interop.resource.is_closed(1); 0 }".into(),
            "std.c.resource",
        ),
        (
            format!("use std.platform.mac.cocoa.foundation as Foundation\n{main}"),
            "std.sys.macos",
        ),
        (
            "fn main() -> int = std.platform.mac.cocoa.foundation.nsstring_utf16_len(\"x\")".into(),
            "std.sys.macos",
        ),
        (
            format!("use std.observability.log as Log\n{main}"),
            "std.log",
        ),
        (
            format!("use std.testing.{{assert_equal}}\n{main}"),
            "std.test",
        ),
        (
            format!("use std.testing.fixture as Fixture\n{main}"),
            "std.test.fixture",
        ),
        (
            format!("use std.system.process as Process\n{main}"),
            "std.os.process",
        ),
        (
            format!("use std.platform.posix.process as Process\n{main}"),
            "std.os.process",
        ),
        (
            format!("use std.platform.system.signal as Signal\n{main}"),
            "std.os.signal",
        ),
        (
            format!("use std.platform.system.daemon as Daemon\n{main}"),
            "std.os.daemon",
        ),
        (
            format!("use std.platform.system.memory as Memory\n{main}"),
            "std.os.memory",
        ),
        (
            "fn main() -> int = { let _ = std.platform.system.process.exit_code(1); 0 }".into(),
            "std.os.process",
        ),
    ] {
        let output = run(&["--engine", "mir", "-c", &source]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{source}");
        assert!(
            stderr.contains("language.module.moved") && stderr.contains(&format!("`{new}`")),
            "{source}: {stderr}"
        );
    }
}

#[test]
fn operations_left_in_a_split_module_keep_their_names() {
    let collect = "use base.builtin.list as List\nuse std.collections.iter as StdIter\nfn main() -> int = {\n  match StdIter.collect_set(List.iter(List.singleton(3))) with\n  | Ok(_) -> println(\"collected\")\n  | Err(_) -> println(\"rejected\")\n  0\n}\n";
    let sort = "use base.builtin.list as List\nuse std.collections.list as StdList\nfn main() -> int = {\n  let xs = StdList.sort_by([3, 1, 2], x => x)\n  println(\"{List.fold(xs, 0, (sum, x) => sum * 10 + x)}\")\n  0\n}\n";
    // MIR 実行は `sort_by` に対応していない。
    for (engine, source, expected) in [
        ("mir", collect, "collected\n"),
        ("aot", collect, "collected\n"),
        ("aot", sort, "123\n"),
    ] {
        let output = run(&["--engine", engine, "-c", source]);
        assert!(output.status.success(), "{engine}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{engine}"
        );
    }
}

#[test]
fn a_retired_operation_names_its_replacement() {
    let table = "std.collections.table";
    let diagnostic = "std.errors.diagnostic";
    for (module, operation, replacement) in [
        (table, "load_csv(\"in.csv\")", "Table.from_csv"),
        (
            table,
            "load_csv_with_header(\"in.csv\")",
            "Table.from_csv_with_header",
        ),
        (table, "to_map(Module.new_table())", "Table.freeze"),
        (diagnostic, "emit(Module.from_error(\"x\"))", "Diag.render"),
        (diagnostic, "new_uuid()", "std.random.uuid.v4"),
        ("std.cli", "dispatch(1, 2)", "Cli.parse(command, argv())"),
        ("std.parse", "delimited(1, 2, 3)", "Parse.between"),
        ("std.os.env", "get_temp_dir()", "Env.temp_dir"),
        ("std.platform.system.env", "get_env(\"A\")", "Env.get "),
        (
            "std.platform.system.env",
            "set_env(\"A\", \"\")",
            "Env.set ",
        ),
        (
            "std.platform.system.env",
            "remove_env(\"A\")",
            "Env.remove ",
        ),
        (
            "std.os.process",
            "spawn_handle(\"a\", [])",
            "Process.spawn ",
        ),
        ("std.os.process", "into_child(1)", "Child "),
        (
            "std.os.process",
            "wait_with_options(1, 2)",
            "Process.wait_output",
        ),
        (
            "std.os.process",
            "collected_output(1)",
            "Process.wait_output",
        ),
        ("std.io.stream", "open_reader(\"a\")", "std.io.open(path)"),
        (
            "std.io.stream",
            "open_writer(\"a\", 1)",
            "std.io.create(path, options)",
        ),
        (
            "std.time",
            "duration(1, 2)",
            "std.time.duration.from_seconds",
        ),
        (
            "std.time.duration",
            "seconds(1)",
            "std.time.duration.from_seconds",
        ),
        ("std.time", "timer(1)", "std.time.deadline.after"),
        ("std.net.http", "try_client(1)", "std.net.http.client "),
    ] {
        let source = format!(
            "use {module} as Module\nfn main() -> int = {{ let _ = Module.{operation}; 0 }}"
        );
        let output = run(&["--engine", "mir", "-c", &source]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{source}");
        assert!(
            stderr.contains("language.scope.unresolved_ident") && stderr.contains(replacement),
            "{source}: {stderr}"
        );
    }
}

#[test]
fn cli_parses_program_arguments_only_when_the_caller_passes_them() {
    let source = r#"use std.cli as Cli

fn main() -> int !{io, process} = {
  let command = Cli.command("tool", "", Cli.flag("verbose", ""))
  let given = match Cli.parse(command, argv()) with
    | Ok(value) -> if value then 1 else 2
    | Err(_) -> 3
  let empty = match Cli.parse(command, []) with
    | Ok(value) -> if value then 1 else 2
    | Err(_) -> 3
  println("{given}{empty}")
  0
}
"#;
    for engine in ["mir", "aot"] {
        let output = run(&["--engine", engine, "-c", source, "--", "--verbose"]);
        assert_eq!(output.status.code(), Some(0), "{engine}: {output:?}");
        assert_eq!(output.stdout, b"12\n", "{engine}: {output:?}");
    }
    let omitted = source.replace("command, argv()", "command");
    let output = run(&["--engine", "mir", "-c", &omitted]);
    assert!(!output.status.success(), "{output:?}");
}

#[test]
fn a_table_reads_csv_text_the_same_way_in_mir_and_aot() {
    let source = r#"use std.collections.table as Table

fn show(result: Result<Table<string, string>, Diagnostic>) -> () = {
  match result with
  | Ok(table) -> println("{Table.len(table)}")
  | Err(error) -> println(error.message)
}

fn main() -> int = {
  let text = "key,value\nz,\"a,b\"\ny,\n"
  show(Table.from_csv(text))
  show(Table.from_csv_with_header(text))
  show(Table.from_csv(""))
  show(Table.from_csv("a,1\nb"))
  show(Table.from_csv("a,1\na,2"))
  0
}
"#;
    let expected = "3\n2\n0\n\
        expected 2 CSV fields, found 1 at data record 2 (line 2, byte 4)\n\
        duplicate CSV key \"a\" at data record 2 (line 2, byte 4), \
        first seen at data record 1 (line 1, byte 0)\n";
    for engine in ["mir", "aot"] {
        let output = run(&["--engine", engine, "-c", source]);
        assert!(output.status.success(), "{engine}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{engine}"
        );
    }
}

#[test]
fn programs_cannot_name_the_runtime_layer() {
    for source in [
        "use base.runtime\nfn main() -> int = 0",
        "use base.runtime as Runtime\nfn main() -> int = 0",
        "use base.runtime.{timeout}\nfn main() -> int = 0",
        "fn main() -> int = { let _ = base.runtime.async.cancel_token_new(); 0 }",
    ] {
        let output = run(&["--engine", "mir", "-c", source]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{source}");
        assert!(
            stderr.contains("language.module.item_unresolved")
                || stderr.contains("language.scope.unresolved_ident"),
            "{source}: {stderr}"
        );
    }
}
