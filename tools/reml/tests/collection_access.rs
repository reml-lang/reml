//! `List`・`Map`・`Table` の取得と更新を、公開 CLI の各実行方式で確かめる。
use std::process::{Command, Output};

/// Table を AOT で扱えるのは macOS arm64 だけなので、ほかの環境では MIR だけを確かめる。
fn engines() -> &'static [&'static str] {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        &["mir", "aot"]
    } else {
        &["mir"]
    }
}

fn run(engine: &str, source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", engine, "--profile", "debug", "-c", source])
        .output()
        .expect("Reml のプログラムを実行する")
}

fn expect_output(source: &str, expected: &str) {
    for engine in engines() {
        let output = run(engine, source);
        assert!(output.status.success(), "{engine}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected, "{engine}");
    }
}

fn expect_panic(source: &str, stdout: &str, message: &str) {
    for engine in engines() {
        let output = run(engine, source);
        assert!(!output.status.success(), "{engine}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{engine}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("execution.program.panic"), "{engine}: {stderr}");
        assert!(stderr.contains(message), "{engine}: {stderr}");
    }
}

#[test]
fn methods_read_and_update_list_map_and_table() {
    expect_output(
        include_str!("fixtures/reliability/collections/access_methods.reml"),
        "3 8 true 2 2 10 3\n1 10 false false 3 true\n1 false\n2 2 1 2 2\nc 13\n11 2 3\n\
         b=103\nc=1\na=9\n3 3 103 true true 1 false\n",
    );
}

#[test]
fn bytes_are_read_by_position_and_as_numbers() {
    expect_output(
        include_str!("fixtures/reliability/modules/bytes_reads.reml"),
        concat!(
            "len 8 first 255 last 63\n",
            "get 1 - -\n",
            "sum 901\n",
            "i8 -2 -\n",
            "u16 65279 65534\n",
            "i16 -257 -\n",
            "u32 2147614463 -\n",
            "i32 -2147352833 -130688\n",
            "u64 18446182773023621183 -\n",
            "i64 -561300685930433\n",
            "f32 1.5 -\n",
            "f64 0.12500005960827562 -\n",
            "slice 4 1.5\n",
            "at 128\n",
        ),
    );
    for index in [-1, 2] {
        expect_panic(
            &format!(
                "use std.text.bytes\nfn main() -> int {{\n  let _ = println(\"start\")\n  match bytes.from_list([1, 2]) with\n  | .Ok(data) -> data[{index}]\n  | .Err(_) -> 9\n}}\n"
            ),
            "start\n",
            "bytes index is out of range",
        );
    }
}

#[test]
fn json_values_are_read_by_key_position_and_kind() {
    expect_output(
        include_str!("fixtures/reliability/modules/json_reads.reml"),
        concat!(
            "path 7 - -\n",
            "name 箱 true\n",
            "null true false\n",
            "items 5\n",
            "-/- - {\"primitive\":7}\n",
            "2/2 - 2.0\n",
            "-/2.5 - 2.5\n",
            "-/18446744073709552000 - 18446744073709551615\n",
            "-/- x \"x\"\n",
            "field true\n",
            "other false false false\n",
            "std.encode.json.invalid_input\n",
            "std.encode.json.depth_limit_exceeded\n",
        ),
    );
}

/// 要素の多い値を読み、`List` を解放する。AOT で行う。
#[test]
fn large_json_and_bytes_are_read_without_copying_the_input() {
    if !engines().contains(&"aot") {
        return;
    }
    let output = run(
        "aot",
        include_str!("fixtures/reliability/modules/large_reads.reml"),
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "65800100 350001\n");
}

#[test]
fn table_update_moves_unique_values_through_the_callback() {
    expect_output(
        include_str!("fixtures/reliability/collections/table_update_owned.reml"),
        "2\nodd\n3 4\n",
    );
}

#[test]
fn option_and_result_methods_return_owned_values() {
    expect_output(
        include_str!("fixtures/reliability/collections/option_result_values.reml"),
        "4 5 11 3\n5 7 11 4 9 true\n0.5 空 true\n",
    );
}

#[test]
fn branches_and_pipelines_keep_the_values_they_choose() {
    expect_output(
        include_str!("fixtures/reliability/collections/branch_owned_values.reml"),
        "143500 10200 100798\n",
    );
}

/// 呼び出しのたびに作るクロージャ、`Iter`、文字列、`Table` などを残さない。使用量は macOS の関数で調べる。
#[test]
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn temporary_closures_and_iterators_are_released() {
    for optimization in ["0", "2"] {
        let output = Command::new(env!("CARGO_BIN_EXE_reml"))
            .args(["run", "--engine", "aot", "--optimization", optimization])
            .args(["--capability", "ffi", "--capability", "native", "-c"])
            .arg(include_str!(
                "fixtures/reliability/collections/released_values.reml"
            ))
            .output()
            .expect("Reml のプログラムを実行する");
        assert!(output.status.success(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), "18 18\n36 28 38\n終了\n");
    }
}

/// 値を返す型の関数が必ず停止しても、ビルドできる。
#[test]
fn functions_that_always_panic_build_for_every_scalar_result() {
    for (ty, test) in [
        ("i32", "== 1"),
        ("u32", "== 1"),
        ("char", "== 'a'"),
        ("i64", "== 1"),
        ("string", "== \"a\""),
    ] {
        expect_panic(
            &format!(
                "fn stop() -> {ty} = panic(\"止まる\")\nfn main() {{\n  println(\"start\")\n  if stop() {test} {{ println(\"続いた\") }}\n}}\n"
            ),
            "start\n",
            "止まる",
        );
    }
}

#[test]
fn expect_reports_its_message() {
    expect_panic(
        "fn main() {\n  let value: Option<int> = .None\n  println(\"start\")\n  let _ = value.expect(\"値がない\")\n}\n",
        "start\n",
        "値がない",
    );
}

#[test]
fn table_update_removes_the_key_when_the_callback_panics() {
    expect_panic(
        "use std.collections.table as Table\nfn main() {\n  let t: Table<string, int> = Table.new_table()\n  t[\"a\"] = 1\n  t[\"b\"] = 2\n  defer { println(\"{t.len()}\") }\n  t.update(\"a\", _ => panic(\"stop\"))\n}\n",
        "1\n",
        "stop",
    );
}

#[test]
fn table_update_rejects_the_same_table_inside_the_callback() {
    expect_panic(
        "use std.collections.table as Table\nfn main() {\n  let t: Table<string, int> = Table.new_table()\n  let other = Table.share(t)\n  t.update(\"a\", v => { other[\"b\"] = 2; v })\n}\n",
        "",
        "借用が競合",
    );
}

#[test]
fn a_missing_key_panics_before_the_right_hand_side() {
    let message = "指定したキーが `Table<string, int>` にありません";
    expect_panic(
        "use std.collections.table as Table\nfn main() {\n  let t: Table<string, int> = Table.new_table()\n  defer { println(\"{t.len()}\") }\n  t[\"a\"] += { println(\"rhs\"); 1 }\n}\n",
        "0\n",
        message,
    );
    expect_panic(
        "use base.builtin.map as Map\nfn main() {\n  let m: Map<int, string> = Map.empty().insert(3, \"three\")\n  println(m[3])\n  println(m[0])\n}\n",
        "three\n",
        "指定したキーが `Map<int, string>` にありません",
    );
}

#[test]
fn user_types_convert_through_format_independent_data() {
    expect_output(
        include_str!("fixtures/reliability/modules/encode_data.reml"),
        include_str!("fixtures/reliability/modules/encode_data.stdout"),
    );
}

#[test]
fn records_and_derived_types_convert_without_handwritten_code() {
    expect_output(
        include_str!("fixtures/reliability/modules/encode_derive.reml"),
        include_str!("fixtures/reliability/modules/encode_derive.stdout"),
    );
}

#[test]
fn json_encode_and_decode_agree_between_engines() {
    expect_output(
        include_str!("fixtures/reliability/modules/json_encode.reml"),
        include_str!("fixtures/reliability/modules/json_encode.stdout"),
    );
}

#[test]
fn json_and_map_literals_build_the_same_values_on_both_engines() {
    expect_output(
        include_str!("fixtures/reliability/modules/json_literal.reml"),
        include_str!("fixtures/reliability/modules/json_literal.stdout"),
    );
}

#[test]
fn json_values_are_read_by_view_and_path() {
    expect_output(
        include_str!("fixtures/reliability/modules/json_read.reml"),
        include_str!("fixtures/reliability/modules/json_read.stdout"),
    );
}

#[test]
fn toml_documents_and_declared_types_round_trip() {
    expect_output(
        include_str!("fixtures/reliability/modules/toml_codec.reml"),
        include_str!("fixtures/reliability/modules/toml_codec.stdout"),
    );
}

#[test]
fn record_fields_are_found_by_name() {
    expect_output(
        include_str!("fixtures/reliability/modules/record_field_names.reml"),
        "p: m\np: m\nwp: m\nwp: m\np: m\nwp: m\n",
    );
}

#[test]
fn regular_expressions_agree_between_engines() {
    expect_output(
        include_str!("../../../tests/examples/practical/std_text/regex/canonical.reml"),
        include_str!("../../../tests/examples/practical/std_text/regex/canonical.stdout"),
    );
}
