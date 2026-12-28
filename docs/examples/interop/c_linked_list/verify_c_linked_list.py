"""macOS の LLVM AOT で連結リストの C ABI と実行結果を照合する。"""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
COMPILER = ROOT / "compiler"
SOURCE = HERE / "main.reml"
C_SOURCE = HERE / "c_linked_list.c"

VALUE_ABI_C = """
static int32_t *example_cell = &tail.value;

struct Envelope {
    int32_t untouched;
    struct Node payload;
};

static struct Envelope envelope = { 71, { 0, NULL } };

struct Envelope *example_envelope(void) {
    return &envelope;
}

int32_t example_check_envelope(void) {
    return envelope.untouched == 71 && envelope.payload.value == 41
        && envelope.payload.next == &head;
}

struct Node example_list_attach(struct Node value, struct Node *next) {
    value.next = next;
    return value;
}

struct Node example_list_with_value(struct Node node, const int32_t *value) {
    node.value = *value;
    return node;
}

struct PointerRow {
    struct Node *links[2];
};

struct PointerRow example_reverse_row(struct PointerRow row) {
    struct Node *first = row.links[0];
    row.links[0] = row.links[1];
    row.links[1] = first;
    return row;
}

int32_t * const *example_cell_address(void) {
    return &example_cell;
}
"""

VALUE_ABI_REML = """
use std.interop.c.pointer as C
struct Node { value: i32, next: Option<CMutPtr<Node>> }
struct Envelope { untouched: i32, payload: Node }
struct PointerRow { links: [Option<CMutPtr<Node>>; 2] }
extern "C" {
  fn example_list_head() -> CMutPtr<Node>;
  fn example_list_checksum(head: Option<CPtr<Node>>) -> i32;
  fn example_list_attach(value: Node, next: Option<CMutPtr<Node>>) -> Node;
  fn example_list_with_value(node: Node, value: CPtr<i32>) -> Node;
  fn example_reverse_row(row: PointerRow) -> PointerRow;
  fn example_cell_address() -> CPtr<CMutPtr<i32>>;
  fn example_envelope() -> CMutPtr<Envelope>;
  fn example_check_envelope() -> i32;
}

unsafe fn main() -> int {
  unsafe {
    let head = example_list_head()
    let row = example_reverse_row(PointerRow { links: [None, Some(head)] })
    if example_list_checksum(row.links[0]) != 12 || example_list_checksum(row.links[1]) != 0 { return 3 }
    let node = example_list_attach(Node { value: 41, next: None }, Some(head))
    let envelope = example_envelope()
    C.store_field_unchecked(envelope, "payload", node)
    let payload = C.load_field_unchecked(C.as_const(envelope), "payload")
    let bytes: CPtr<u8> = C.cast(envelope)
    if example_list_with_value(payload, C.cast(C.offset(bytes, 8))).value != 41 { return 4 }
    let cell = C.load_unchecked(example_cell_address())
    let before = C.load_unchecked(C.as_const(cell))
    let linked = match payload.next {
      | Some(next) -> C.load_unchecked(next)
      | None -> return 2
    }
    C.store_unchecked(cell, linked.value + payload.value)
    let after = example_list_checksum(Some(head))
    let envelope_ok = example_check_envelope()
    if before == 2 && after == 52 && envelope_ok == 1 { 0 } else { 1 }
  }
}
"""


def run(args, work, env=None):
    completed = subprocess.run(
        args, cwd=work, env=env, capture_output=True, text=True, timeout=120
    )
    if completed.returncode:
        try:
            report = json.loads(completed.stdout)
            detail = "\n".join(item["message"] for item in report["diagnostics"])
        except (ValueError, KeyError, TypeError):
            detail = completed.stdout
        raise RuntimeError(
            f"{args[0]} の終了値は {completed.returncode}\n{detail}\n{completed.stderr}"
        )
    return completed.stdout


def verify(work):
    reml = os.environ.get("REML", ROOT / "tools/reml/target/debug/reml")
    frontend = os.environ.get("REML_FRONTEND", COMPILER / "frontend/target/debug/reml_frontend")
    backend = os.environ.get("REML_BACKEND", COMPILER / "backend/llvm/target/debug/reml_backend")
    runtime = Path(
        os.environ.get("REML_RUNTIME_PATH", ROOT / "runtime/native/build/libreml_runtime.a")
    ).resolve(strict=True)
    obj = work / "c_linked_list.o"
    archive = work / "libreml_c_linked_list.a"
    mir = work / "c_linked_list.json"
    ir = work / "c_linked_list.ll"
    c_source = work / "c_linked_list.c"
    value_probe = work / "value_abi.reml"

    c_source.write_text(C_SOURCE.read_text() + VALUE_ABI_C)
    value_probe.write_text(VALUE_ABI_REML)
    run(["xcrun", "clang", "-std=c11", "-Wall", "-Wextra", "-Werror", "-c",
         c_source, "-o", obj], work)
    run(["xcrun", "libtool", "-static", "-o", archive, runtime, obj], work)
    run([frontend, "--output", "json", "--emit-mir", mir, SOURCE], work)
    for target in ["arm64-apple-darwin", "x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"]:
        run([backend, "--mir", mir, "--target", target, "--emit-llvm", ir], work)
        llvm = ir.read_text()
        assert "declare ptr @example_list_head()" in llvm, target
        assert "declare ptr @example_list_end()" in llvm, target
        assert "@__reml_box_nullable_c_address" in llvm, target
        assert "@__reml_unbox_nullable_c_address" in llvm, target
        assert "declare i32 @example_list_checksum(ptr)" in llvm, target
        assert re.search(r"getelementptr inbounds i8, ptr %\S+, i64 8\b", llvm), target
        assert re.search(r"load i32, ptr %c_pointer_field\d+, align 4", llvm), target
        assert re.search(r"load ptr, ptr %c_pointer_field\d+, align 8", llvm), target
        assert re.search(r"store i32 %\S+, ptr %c_pointer_field\d+, align 4", llvm), target
        assert re.search(r"store ptr %\S+, ptr %c_pointer_field\d+, align 8", llvm), target
        assert "call ptr @reml_c_struct_record_from_v1" not in llvm, target
        assert "@reml_raw_memory_register_handle_v1" not in llvm, target
    env = dict(os.environ, REML_RUNTIME_PATH=str(archive))
    output = run([reml, "run", "--engine", "aot", "--backend", "llvm", "--capability", "ffi", SOURCE],
                 work, env)
    assert output == "312\n", output
    run([reml, "run", "--engine", "aot", "--backend", "llvm", "--capability", "ffi", value_probe],
        work, env)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stdout", action="store_true", help="Reml の標準出力を表示する")
    args = parser.parse_args()
    with TemporaryDirectory(prefix="reml-c-linked-list.") as directory:
        output = verify(Path(directory))
    if args.stdout:
        sys.stdout.write(output)
    else:
        print("macOS AOT の連結リスト・値渡し・二重ポインタと 3 ターゲットの LLVM IR を確認")
