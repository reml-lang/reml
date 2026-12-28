//! `asm` 式を、公開 CLI の AOT で確かめる。正式対応の macOS arm64 が対象。
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

use std::process::{Command, Output};

fn run(optimization: &str, source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot", "--optimization", optimization])
        .args(["--capability", "native.asm", "-c", source])
        .output()
        .expect("Reml のプログラムを実行する")
}

fn program(body: &str) -> String {
    format!(
        "@cfg(target_arch: \"aarch64\")\n\
         fn main() -> () !{{native, unsafe, io}} {{\n{body}\n  println(\"end\")\n}}\n"
    )
}

#[test]
fn operands_and_results_keep_their_values() {
    for optimization in ["0", "2"] {
        let output = run(optimization, include_str!("fixtures/asm/operands.reml"));
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "255 -128 65535 -32768\n200 201\n255 0\n42\nindex 0\nindex 1\nindex 2\n\
             402110\n15\n0 42\n2.5\n23\n30\n1000\n7\n",
            "O{optimization}"
        );
    }
}

#[test]
fn memory_and_destroyed_inputs_are_read_in_place() {
    for optimization in ["0", "2"] {
        let output = run(optimization, include_str!("fixtures/asm/places.reml"));
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "3 48\nindex 1\n65540\n4950\n181177\n2\n",
            "O{optimization}"
        );
    }
}

#[test]
fn operands_reach_elements_memory_and_pointers() {
    for optimization in ["0", "2"] {
        let output = run(optimization, include_str!("fixtures/asm/elements.reml"));
        assert!(output.status.success(), "O{optimization}: {output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "array_elements=205307\nbyte_element=200\nread_write=400342\n\
             read_write_float=42\nmemory_outputs=77042\naddr_of_pointer=42\n",
            "O{optimization}"
        );
    }
}

/// `brk` は届けば必ず止まるので、命令が残ったかどうかが終了の仕方に現れる。
#[test]
fn only_pure_assembly_is_removed_when_its_result_is_unused() {
    let trap = |options: &str| {
        program(&format!(
            "  let _ = unsafe asm -> (y: i64) {options} {{ \"brk #1\\nmov $y, #0\" }}"
        ))
    };
    let removed = run("2", &trap("options(pure)"));
    assert!(removed.status.success(), "{removed:?}");
    assert_eq!(String::from_utf8_lossy(&removed.stdout), "end\n");
    for options in ["", "options(nomem, preserves_flags)"] {
        let kept = run("2", &trap(options));
        assert!(!kept.status.success(), "{options}: {kept:?}");
    }
}

#[test]
fn an_index_is_checked_before_the_assembly_runs() {
    for operand in [
        "cell: mem xs[i]",
        "cell: var mem xs[i]",
        "cell: var xs[i]",
        "cell: xs[i]",
    ] {
        for optimization in ["0", "2"] {
            let output = run(
                optimization,
                &program(&format!(
                    "  defer {{ println(\"defer\") }}\n  var xs = [1, 2]\n  let i: i64 = len(xs)\n  \
                     unsafe asm({operand}) {{ \"brk #1 // $cell\" }}"
                )),
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(!output.status.success(), "{operand}: {output:?}");
            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                "defer\n",
                "{operand}"
            );
            assert!(
                stderr.contains("execution.program.panic"),
                "{operand} O{optimization}: {stderr}"
            );
        }
    }
}

/// 組み立てられない命令は、文字列の書き方や展開の回数によらず、元の行で一度だけ示す。
#[test]
fn a_rejected_instruction_is_shown_at_its_source_line() {
    let source = r##"@cfg(target_arch: "aarch64")
fn plain(x: i64) -> i64 !{native, unsafe} = unsafe asm -> (y: i64) { "bogus1 $y, $x" }

@cfg(target_arch: "aarch64")
fn escaped(x: i64) -> i64 !{native, unsafe} = unsafe asm -> (y: i64) { "mov $y, $x\n\tbogus2 $y" }

@cfg(target_arch: "aarch64")
fn lines(x: i64) -> i64 !{native, unsafe} = unsafe asm -> (y: i64) {
  """
  mov $y, $x

  bogus3 $y
  add $y, $y
  """
}

@cfg(target_arch: "aarch64")
fn raw(x: i64) -> i64 !{native, unsafe} = unsafe asm -> (y: i64) { r#"mov $y, $x
  bogus4 $y"# }

@cfg(target_arch: "aarch64")
fn main() -> () !{native, unsafe, io} {
  let call = fn(x: i64) -> i64 { plain(x) + unsafe asm -> (y: i64) { "bogus5 $y, $x" } }
  println("{call(1)} {plain(2)} {plain(3)} {escaped(4)} {lines(5)} {lines(6)} {raw(7)}")
}
"##;
    let position = |text: &str| {
        let at = source.find(text).expect("命令がソースにある");
        let line = source[..at].matches('\n').count() + 1;
        let column = at - source[..at].rfind('\n').expect("前に行がある");
        format!("<command-line>:{line}:{column}: ")
    };
    for optimization in ["0", "2"] {
        let output = run(optimization, source);
        assert!(!output.status.success(), "{output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        for text in [
            "bogus1",
            "bogus2",
            "bogus3",
            "add $y, $y\n",
            "bogus4",
            "bogus5",
        ] {
            let expected = format!("native.asm.instruction: {}", position(text));
            assert_eq!(stderr.matches(&expected).count(), 1, "{text}\n{stderr}");
        }
        assert_eq!(stderr.lines().count(), 6, "O{optimization}\n{stderr}");
    }
}
