# RPPETH-G3 control combinator evidence

判定日時: `2026-08-25 21:28 JST`

## 実装契約

通常MIRのparser replyへ`value`、byte offset、`consumed`、`committed`、expected集合を保持し、次の意味論を追加した。

- `attempt`: 失敗時だけ`consumed=false`、`committed=false`へ戻す。
- `cut`: 内側の失敗をcommitted failureへ昇格する。
- `cut_here`: offsetを進めず成功し、以後の失敗へcommitを伝播する。
- `label`: 失敗時のexpected集合を指定名へ置換する。
- `spanned`: 成功値とbyte span `[start,end)`を組にする。
- choice: 未消費かつ未commitの失敗だけ右分岐へfallbackする。

`Parse.run`の通常MIR結果は診断へoffset、consumed、committed、expectedを保持する。`diagnostics_first_message`は診断record全体ではなくmessage fieldを返す。

## 公開semantic oracle

次の全fixtureで`reml check`と`reml run --engine mir`がexit 0になった。

| fixture | oracle |
| --- | --- |
| `attempt_backtrack.reml` | `a`を消費して`b`で失敗した左分岐を巻き戻し、右の`a`が成功する |
| `cut_blocks_fallback.reml` | 同じ左分岐を`cut`すると右へfallbackせず、parse valueは`None`になる |
| `cut_here_blocks_fallback.reml` | `a`直後のzero-width commitにより後続`b`失敗時のfallbackを禁止する |
| `label_expected.reml` | 失敗診断の最初のmessageが`decimal integer`になる |
| `spanned_boundary.reml` | `42x`から値`42`とbyte span `[0,2)`を返す |

既存の`attempt.reml`、`cut.reml`、`label.reml`、`spanned.reml`も通常MIR run exit 0へ昇格した。

## 内部・横断test

`rppeth_parse_control_replyは消費とcommitと期待集合を保持する`は公開fixtureの内部フラグを直接検査する。

- attempt fallback: success、offset 1、consumed true、committed false
- cut failure: failure、offset 1、consumed true、committed true
- cut_here late failure: failure、offset 1、consumed true、committed true
- label: expectedが`["decimal integer"]`
- spanned: value `42`、span `[0,2)`

`cargo test --manifest-path compiler/interpreter/Cargo.toml --lib`は35件passした。route matrixは49行となり、5 operationのMIR preflight/public-e2eをsupportedとしてcontracts validatorで固定する。

