# 変更履歴

変更の作成者が利用者に影響する点を「未リリース」に追記します。リリース担当者は公開時に対象の版、日付、移行手順を確認し、版ごとに整理します。

## 未リリース

- `&string` の値を、比較、文字列の連結、補間、`format`、`string` 型の引数で `string` として使えるようにしました。
- 引数の型が `&string` の関数に `string` の値を渡せるようにしました。以前は型エラーになり、呼び出す方法がほとんどありませんでした。[文字列型の名前と借用](spec/values/values-and-types.md#a1-プリミティブ基本型)
- 文字列（借用型 `&string` を含む）の `len()`（UTF-8 のバイト数）、`is_empty()`、`starts_with()` と、文字列・数値・`bool`・`char` の `to_string()` が、型検査を通った後に実行で失敗する不具合を直しました。MIR では実行時エラー、AOT では一部が panic や異常終了になっていました。[メソッド形の呼び出し](libraries/std/text/reference.md#メソッド形の呼び出し)
- [軽量 IDE](tools/ide/native/README.md#windows移植中) の Windows 版（移植中）を追加しました。編集、タブ、ファイル一覧、検索と置換、実行と検査、言語サーバー、設定、Vim / Emacs が使えます。支援技術にはファイル一覧、タブ、検索欄を公開しますが、本文は公開していません。
- `libwindowhost` の Windows 版で独自のキー反復を指定できるようにし、`libuisurface` の Windows 版の描画のちらつきを直しました。
- 公開 CLI とデバッガのビルド・試験の入口を [tools/reml](tools/reml/README.md) に移しました。CLI の実行ファイル名は `reml` です。
- [構文解析](compiler/syntax/README.md)、[意味解析](compiler/analysis/README.md)、[整形](tools/fmt/README.md)、[言語サーバー](tools/lsp/README.md)を個別に検査できます。
- [標準ライブラリ](libraries/std/README.md)の各分野から宣言、実装、適合例をたどれます。言語サーバーは `std.parse.run` などの補完候補に公開署名と実行方式ごとの対応状況を表示します。
- Reml が権利を持つコード、文書、書籍、作例と C ライブラリに [MIT または Apache-2.0](LICENSE) を適用しました。
- [言語仕様書](spec/README.md)の規則から、受理・拒否の例と期待結果を参照できます。旧 ID と入力の関係を[適合例の一覧](tests/conformance/cases.json)に残しています。
- 日常の検査と CI で使う[対象別のコマンド](dev/xtask/README.md)を追加しました。
- `reml run --engine mir` と `reml_frontend` の起動を高速化しました。標準ライブラリ契約を呼び出しごとに組み立て直していたのをやめ、`hello` の起動が約 390 ms から約 35 ms になりました（出力は変わりません）。言語サーバーの試験も同様に短くなります。
- trait の実装で `&self`、`Self`、`Self.Item` を trait と同じように書くと `typeclass.impl.signature_mismatch` で拒否されていたのを直しました。同じ診断の「実際」の署名に関数本体が混ざらないようにしました。
- `&self` のメソッドを、値からそのまま `x.show()` や `P.show(x)` の形で呼べるようにしました（`int`・`string`・直和型・レコード・総称 impl・型引数経由）。AOT で総称型の借用引数を解決できなかった不具合と、impl 内で関連型を `Item` と書けなかった不具合も直しました。
