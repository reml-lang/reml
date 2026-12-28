//! `inline_asm` のオペランドを、公開 CLI の AOT で確かめる。正式対応の macOS arm64 が対象。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Output};

fn run(optimization: &str, source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--optimization", optimization])
        .args(["--capability", "native.inline_asm", "-c", source])
        .output()
        .expect("Reml のプログラムを実行する")
}

#[test]
fn operands_reach_elements_memory_and_pointers() {
    for optimization in ["0", "2"] {
        let output = run(
            optimization,
            include_str!("fixtures/inline_asm/operands.reml"),
        );
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "array_elements=205307\nbyte_element=200\nread_write=400342\n\
             read_write_float=42\nmemory_outputs=77042\naddr_of_pointer=42\n",
            "O{optimization}"
        );
    }
}

fn program(body: &str) -> String {
    format!(
        "@cfg(target_os: \"macos\")\n@cfg(target_arch: \"aarch64\")\n\
         fn main() -> i64 !{{native, unsafe}} {{\n{body}\n  0\n}}\n"
    )
}

#[test]
fn outputs_follow_the_places_assignment_accepts() {
    for (body, code) in [
        (
            "var t = (0, 0)\n  unsafe { inline_asm(\"nop\", outputs(\"=r\": t.0)) }",
            "native.inline_asm.output_invalid",
        ),
        (
            "let xs = [0, 0]\n  unsafe { inline_asm(\"nop\", outputs(\"=r\": xs[0])) }",
            "native.inline_asm.output_invalid",
        ),
        (
            "var g = [[0, 0], [0, 0]]\n  unsafe { inline_asm(\"nop\", outputs(\"=r\": g[0][1])) }",
            "native.inline_asm.output_invalid",
        ),
        (
            "var xs = [0, 0]\n  unsafe { inline_asm(\"nop\", outputs(\"=r\": xs[2])) }",
            "language.collection.index_out_of_bounds",
        ),
    ] {
        let output = run("0", &program(body));
        assert!(!output.status.success(), "{body}: {output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(code), "{body}: {stderr}");
    }
}

#[test]
fn an_element_output_checks_its_index_when_it_runs() {
    let output = run(
        "0",
        &program("var xs = [0, 0]\n  let i: i64 = 2\n  unsafe { inline_asm(\"mov $0, #1\", outputs(\"=r\": xs[i])) }"),
    );
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("execution.program.panic"), "{stderr}");
}
