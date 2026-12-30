# 失敗の伝播と回復を選ぶ

[言語仕様](../../../spec/control/failure-and-cleanup.md#c8-try-による失敗の伝播) ・ [実行できる設定読込](../../../tests/conformance/documents/spec/1-1-syntax/propagate_pipe.reml) ・ [保持と回復の11条件](../../../tests/conformance/documents/spec/1-1-syntax/propagate_block.reml)

## パイプのどこで止まるか

```reml
fn load(path: string) -> Result<Config, int> =
  path |> try read_file |> try parse_config |> validate
```

読込で失敗すれば解析も検証もしない。`|> try read_file()` とも書ける。`|> validate` は最後の結果をそのまま返す。普通の `|>` は `Err` も次の関数に渡すので、途中にある `try` を外すと渡す型が変わる。`Option` でも同じで、`None` が返った時点で打ち切りたい段に `try` を付ける。

成功後に処理が残るなら、`try let config = load(path)` のように値を受け、次の文で使う。更新可能な値には `try var`、既存の変数には `config = try load(path)` を使う。右辺全体の失敗で書き込みを止める。関数を包んだ結果を先に開くときは `x |> (try action)`、成功値のフィールドを読むときは `(try load(path)).port` と書く。

## 旧ブロックを移行する

[旧コード](../../../spec/control/cases/try/block-current.reml) の `first()` は `Err(11)`、`last()` は `Ok(42)` を返す。従来の `try { first(); last() }` は末尾まで進んで42になった。現在は最初の失敗で止まり、登録済みの `defer` を内側から実行して11を返す。`try ({ … })` でも同じ。`migration.try_block.intermediate` が出る箇所では、次のどの動作が必要かを選ぶ。

```reml
// 各段を検査する。失敗時はその場で関数から戻る
fn stop() -> Result<int, int> =
  Ok(try { let _ = first(); last() })

// 失敗も値として残す。keep はこの初期化だけに作用する
fn recover() -> Result<int, int> =
  Ok(try {
    keep let saved = first()
    match saved with
    | Err(_) -> last()
    | Ok(_) -> Ok(0)
  })

// 末尾だけを検査する。途中の結果は通常の変数で受ける
fn tail_only() -> Result<int, int> {
  let result = { let saved = first(); last() }
  Ok(try result)
}
```

`tail_only` は成功後の処理がなければ末尾を `result` にできる。`keep var` は可変な束縛を作る。後の再代入や右辺に自分で書いた `try` に保持の効果は及ばない。

入れ子の `Result` は一層ずつ開く。`let inner = fetch(k)` で外側を開き、内側を `match inner with …` で処理できる。`try let inner = fetch(k)` と明記しても二度は開かない。型注釈で伝播を抑えることはできない。エラー型を変える場合は `map_err` などで変換してから伝播する。

## 実行範囲を読む

- `try (match …)` と `try (if …)` は選んだ枝の結果に作用する。旧 `try match …` の移行には括弧を加える。途中の処理も検査するときは `try { … }` に入れる。
- `if let Ok` と `while let Ok` で一時的な失敗を見落とす警告が出たら、回復なら `match`、失敗を返す反復なら [`Result<Option<T>, E>` の例](../../../spec/control/cases/try/loop-result.reml)を使う。
- `with` の中の `return` と `try` はそのコールバックから戻る。外で検査するのは呼び出しの結果。`unsafe` の中には自動伝播が及び、ラムダ、`spawn` の式、`defer` の中には及ばない。後始末からは脱出できない。
- `spawn { … }` のブロックは子の中で動くので、`try { … }` の自動伝播は及ばない。子の `Err` ですぐに抜けるには `try spawn 式` と書く。`join`、`yield` は最後の値に一度作用する。子の結果が `Result` なら、`join` はその `Result` を返す。

[軽量 IDE](../../../tools/ide/native/README.md) の F1 で、伝播する値の型と戻り先を確認できる。LSP のコードアクションでは `try` ブロックを明示形へ展開できる。例えば `try { let n = read(1); n }` は `{ let n = try (read(1)); n }` になる。複数文からなる非同期操作の入力を分割するときも、元のブロックを初期化式に残して捕捉と後始末の範囲を保つ。編集結果を再解析・型検査できた候補を提示する。
