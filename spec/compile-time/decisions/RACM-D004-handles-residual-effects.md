# RACM-D004: `@handles` と残余効果

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved / selected shapeのみ実装対象`
- 決定日時: `2026-09-02 08:12 JST`

## 決定

`@handles(E1, E2)` は、function / impl function / handlerが内部で確実に捕捉するeffect identity集合 `Σ_handles` を宣言するexperimental契約とする。

- 引数は一件以上のqualified effect identity。
- 各identityは同一moduleで解決可能でなければならない。
- 実装されたhandler clauseが対象effectの全operationを覆うときだけ、そのeffectを捕捉済みとする。
- bodyの推論効果を `Σ_before`、証明済み捕捉集合を `Σ_caught` とし、`Σ_after = Σ_before - Σ_caught` とする。
- 宣言値は `Σ_handles ⊆ Σ_caught` を満たさなければならない。
- 外部の `allows_effects` がある場合は `Σ_after ⊆ allows_effects` を要求する。
- nested handlerは内側から計算し、forwardingされたoperationは捕捉済みに数えない。

## selected shape

最初にclosed effect row、同一moduleのnamed effect、全operation clauseを持つlexical handlerだけを選定する。open row、polymorphic effect、dynamic handler injection、partial forwardingは意味を証明できるまで `language.attribute.unsupported` で拒否する。

## 移行規則

現行の「effect名の存在確認だけで成功」は廃止する。residual checkerへ接続されるまで `@handles` のselected shape以外を成功artifactへ流さない。

## 必須反例

- 文字列引数
- 未知effect
- 宣言したが実際には捕捉しないeffect
- operation不足のhandler
- forwardingによって残るeffect
- `allows_effects` を超える `Σ_after`
