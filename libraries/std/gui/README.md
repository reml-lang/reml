# std.gui

窓、入力、画面の部品、描画、イベントの待機を扱う。

[利用者向けの契約](reference.md) · [部品](gui.reml) · [イベント](events.reml) · [低水準の宣言](api/values.rs) · [権限と所有権](src/mod.rs) · [型検査](../../../compiler/frontend/tests/typeck_std_gui.rs) · [作例](../../../tests/examples/gui/README.md)

`std.gui` と `std.gui.events` は Reml で書き、低水準の `std.gui.native` を呼ぶ。`std.gui.native` の実装は、C で書いた[自作のライブラリ](../../native/README.md)を通して[外部ライブラリ](../../vendor/README.md)を使う。

まず、窓を開かずに型と権限、所有権を確かめる。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_portable typeck_std_gui::
cargo test --locked --manifest-path runtime/Cargo.toml --lib std_gui::
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_gui
```

macOS arm64 の実際の窓では、[描画を組み込んだランタイム](../../../docs/guides/runtime/gui.md#開発機で実行する)を用意してから試験する。試験用の窓が前面に出るので、終わるまでほかの操作をしない。

```sh
REML_TEST_GUI_EVENTS=1 cargo test --locked --manifest-path runtime/Cargo.toml --test gui_events
cargo test --locked --manifest-path tools/reml/Cargo.toml --test std_gui -- --ignored
```
