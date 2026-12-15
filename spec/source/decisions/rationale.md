# spec/source の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N193 名前参照の起点とドット表記

2026-12-05 JST 採用。`use` とモジュールパス、モジュールや型に属する項目の選択、値のフィールド・メソッドの選択を `.` にそろえる。標準ライブラリの起点は `std`、現在のパッケージは `package`、依存先は `package(Alias)` とする。たとえば `use std.text.unicode`、`use package.app.config as Config`、`use package(Net).api` と書く。一括導入もドット表記で列挙し、導入名と同名衝突はD02の規則に従う。 [変更前のモジュールとインポート](../modules.md#b1-モジュールとインポート) [Kotlinのパッケージとインポート](https://kotlinlang.org/docs/packages.html)

ドットの左側を先に解決し、モジュール、型、値のいずれを指すかに応じて右側の項目を探す。たとえば `config` が値なら `config.load()` はその値のメソッドを探し、見つからなければ値の型を示して診断する。同名のモジュールへの探索には切り替えない。導入名が衝突する場合は、明示した起点や `as` の別名で区別できるようにする。`Config.load()` と `config.load()` のような綴りは読み手への手掛かりとし、解決は宣言に従う。 D01の名前解決 [D02の導入名と衝突](#d02-use-が導入する名前と衝突) [Kotlinの呼び出し解決](https://kotlinlang.org/spec/overload-resolution.html)

例えば型名で呼ぶ `Counter.current(Counter(42))` と、値で呼ぶ `Counter(42).current()` は、左側に書いたものからどちらの呼び出し形かを読める。反映時には、標準・自パッケージ・依存先の参照、個別・一括導入、型と値の呼び出し、同名衝突、値にメソッドが存在しない場合を対照し、意図した定義と診断を確認する。 [変更前の型指定と値の呼び出し例](../../README.ja.md#ソースと名前)

## D09 ソースの収集範囲

2026-12-02 JST 採用。`build.entry` は起動ファイルを指定し、`build.source_root` は `.reml` を収集するディレクトリを指定する。どちらの相対パスも `reml.toml` のあるディレクトリを基準に解決する。`build.source_root` の省略時は `src` を使う。`reml.toml` と同じ階層にソースを置くプロジェクトは `source_root = "."` を明記する。 [変更前のソース収集規則](../modules.md#b1-モジュールとインポート) [標準テンプレート](../../../tools/templates/minimal/reml.toml)

```toml
[build]
entry = "src/bin/main.reml"
source_root = "src"  # 既定値なので省略可
```

`src/main.reml` を `src/bin/main.reml` に移す場合は `entry` を更新し、`src/helpers.reml` は同じ収集範囲に含まれる。起動ファイルが収集範囲の外にある設定は拒否し、診断に起動ファイルと収集ディレクトリの両方を示す。

仕様・処理系への反映時には、マニフェストの定義、ソース収集処理、CLI ガイドを同期する。起動ファイルを同じ収集範囲内で移した場合、省略時の `src`、明示した `.` や別のディレクトリ、範囲外の起動ファイルを公開実行経路で対照する。 [変更前の CLI の規則](../../../docs/guides/tooling/reml-cli-current.ja.md#sourceの実行)

## D02 use が導入する名前と衝突

2026-12-05 JST 追記。`use` の起点と区切りはN193のドット表記に従う。以下の例はD02採択時の記録。 [N193の参照表記](#n193-名前参照の起点とドット表記)

2026-12-02 JST 採用。モジュールパスだけの `use` は、そのモジュールの末尾名または `as` で指定した別名を導入する。標準ライブラリの基本入口にも同じ規則を適用する。項目を修飾なしで使う場合は `::item` や `::{...}` で明示する。モジュールをまとめて導入する `.{...}` では、列挙したモジュールまたはそれぞれの別名を導入する。 [変更前の名前制約](../modules.md#b2-可視性と-use-が導入するシンボル名前制約)

| 書き方 | 導入される名前 |
| --- | --- |
| `use builtin.std.errors` | `errors` |
| `use builtin.std.errors as Errors` | `Errors` |
| `use builtin.std.errors::{ensure, ensure_not_null}` | `ensure` と `ensure_not_null` |

明示した名前が衝突した場合はエラーとし、診断に衝突した名前の両方の導入元を示して `as` での解消を案内する。`Option` や `Result` は Prelude の規則に従う。 [Prelude の組込み型](../../../libraries/std/errors/reference.md#21-型定義)

仕様・処理系への反映時には、基本入口から暗黙に導入されていた項目を参照する例を、修飾付きの呼び出しか明示的な項目導入へ移行する。`use builtin.std.errors` とローカルの `let ensure` が共存する場合、`errors::ensure` と明示導入が同じ関数を参照する場合、明示した導入名の衝突と別名による解消を対照する。 変更前の基本入口の検証
