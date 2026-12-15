# Remlプログラミング書 教材fixture

このディレクトリには[Remlプログラミング](../README.md)の掲載コードを置く。既存のspec、practical、research fixtureを自動的に書籍用へ昇格させず、読者向けcommand、期待結果、対象stageを[`manifest.csv`](manifest.csv)で固定する。

## コード種別

- `runnable`: check/test/runが成功する完全program。
- `check-only`: 型検査までを契約とする例。
- `compile-fail`: 指定診断で失敗するnegative example。
- `runtime-fail`: 指定したprogram exitまたはruntime診断になる例。
- `platform-specific`: target、OS、engine条件を持つ例。利用可能な環境では成功し得るものを無条件のfailure oracleにしない。
- `excerpt`: 完全fixtureから本文へ抜粋する例。
- `schematic`: 実行不能であることを明示する概念図。
- `exercise-solution`: 演習解答。通常の教材と同じ検証を通す。

## 検証

```bash
node dev/book_examples/check.mjs --check \
  --reml-bin tools/reml/target/debug/reml
```

V05のexperimental effect fixtureは明示stage/realmを正準とし、handler oracleは利用可能engineだけを成功判定へ算入する。

検証器は、V08のスナップショット正本を `docs/books/programming/examples/V08/fixtures/snapshots` から読み込む。V08の例を単独で実行する場合は、そのディレクトリを `REML_SNAPSHOT_ROOT` に指定する。

[移行記録](../../../migration/source.json)の `book_fixtures` には、7件の入力について移行時の `source_path` と SHA-256、現在の `path` を記載している。保存されたコマンドの `examples/book/` は、実行時に `docs/books/programming/examples/` と読み替える。

第15巻の [program-design-evidence-bundle.json](V15/fixtures/program-design-evidence-bundle.json) は、以前の再編で `fixture` の先頭が `examples/` から `tests/examples/` に変わった。移行時の SHA-256 は、初回コミット `e8a6df4a2` の `examples/book/V15/fixtures/program-design-evidence-bundle.json` と照合する。

## 本文同期contractの例

`book-example` marker直後の`reml` blockはmanifestのfixture全文と一致しなければならない。

<!-- book-example: V01-E001 -->
```reml
module Main

fn main() -> int {
  0
}
```
