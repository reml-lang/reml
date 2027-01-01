# `std.sys`

> 目的: OS が標準で備えるライブラリの関数を、C の名前と型のまま宣言する。

ほかの標準モジュールにない OS の機能を使うときに、ここの宣言を直接呼ぶ。ファイル、時刻、通信、プロセスなどは、OS によらない [`std.io`](../io/reference.md)、[`std.time`](../time/reference.md)、[`std.net`](../net/reference.md)、[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md) を先に使う。

| モジュール | 対象 | 置いてある宣言 |
| --- | --- | --- |
| `std.sys.macos` | macOS | Objective-C のランタイム、Foundation |

`std.sys.linux` と `std.sys.windows` は、置く宣言がまだない。

標準ライブラリの中で、OS のライブラリを指す `@link` を書けるのは `std.sys` だけである。宣言した関数を使う側は、`@link` を書かずに済む。利用者のプログラムは、[外部関数の宣言](../../../spec/boundaries/native-interop.md#45-ffi)で自分の `@link` を書ける。

## 1. 使い方

```reml
use std.sys.macos as Mac

fn utf16_length(text: std.c.string.CStrView) -> u64 = unsafe {
  let class = Mac.objc_getClass(c"NSString")
  let value = Mac.send_text(Mac.send_id(class, Mac.sel_registerName(c"alloc")), Mac.sel_registerName(c"initWithUTF8String:"), text)
  let length = Mac.send_u64(value, Mac.sel_registerName(c"length"))
  Mac.send_unit(value, Mac.sel_registerName(c"release"))
  length
}
```

- 呼び出しは `unsafe` の中に書く。実行には `ffi` の権限が要る。
- 確保したオブジェクトは自動では解放されない。解放の規則は OS の資料に従う。
- 宣言は対象の OS でだけ有効になる。ほかの OS 向けのビルドで名前を使うと、コンパイル時に拒否する。複数の OS を扱うときは、呼び出す関数を `@cfg(target_os: "macos")` で分ける。
- LLVM の AOT で実行する。MIR では使えない。同じ C 関数を型ごとに宣言した `send_…` は、Cranelift でも使えない。

## 2. `std.sys.macos`

```reml
type Id = Option<CPtr<u8>>

fn objc_getClass(name: CStrView) -> Id
fn sel_registerName(name: CStrView) -> Id
fn send_id(target: Id, selector: Id) -> Id
fn send_text(target: Id, selector: Id, text: CStrView) -> Id
fn send_u64(target: Id, selector: Id) -> u64
fn send_unit(target: Id, selector: Id) -> ()
```

`Id` は Objective-C のオブジェクト、クラス、セレクターを指す。`nil` は `None` になる。`CStrView` は [`std.c.string.CStrView`](../c/reference.md#5-stdcstring) である。

`objc_msgSend` は、送るメッセージの引数と戻り値の型で呼び出すため、型ごとに `send_…` の名前を付けてある。表にない型のメッセージは、プログラムの側で `@link_name("objc_msgSend")` を付けて宣言する。宣言と違う型を返すメッセージを送ったときの動作は定義しない。
