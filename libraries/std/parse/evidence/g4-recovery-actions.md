# RPPETH-G4 Recovery action evidence

判定日時: `2026-08-25 21:36 JST`

## 実装契約

通常MIRへ`recover`、`recover_with_default`、`recover_until`、`recover_with_insert`、`recover_with_context`を追加した。`RunConfig`内のtyped `RecoveryProfile`を解釈し、collect modeかつ`max_diagnostics > 0`の場合だけ同期parserまで前進してfallback値を返す。

成功時の`ParseResult`は次を保持する。

- `value`: actionごとのfallback値
- `recovered=true`
- `span`: recovery開始から同期token消費後まで
- diagnostic: `code=parse.recovered`、元のmessage/offset
- recover metadata: mode、action、sync、insertedまたはcontext
- insert actionのFixIt: `kind=insert_token`とtoken

committed failureもcollect recoveryの対象にし、同期parserが空成功する場合やEOFまで同期点がない場合は前進不能として元の失敗を返す。fail-fast profileおよび`max_diagnostics=0`も回復しない。

## 公開semantic oracle

次のfixtureはすべて`reml check`と`reml run --engine mir`でexit 0となった。

| fixture | oracle |
| --- | --- |
| `recovery_actions.reml` | top-level 5 actionがfallback値を返しrecoveredとなる。defaultはcommitted failureから回復する |
| `recovery_limit.reml` | `max_diagnostics=0`ではvalue Noneかつrecovered false |
| `recovery_no_progress.reml` | empty-success同期parserと欠落同期tokenを回復成功へ昇格しない |

内部test `rppeth_recovery_replyはactionとsyncとlimitを保持する`はdefault/skip/insert/context、sync token、offset 2、FixIt入力、limit 0を直接固定する。`cargo test --manifest-path runtime/Cargo.toml --test api parse_combinator::recover`の既存10件はmax recovery、max resync byte、committed failure、context noteを引き続きowner証拠とする。

## 公開設定境界

現行typed `RecoveryProfile`が公開する上限は`max_diagnostics`であり、runtime extensionが持つ`max_resync_bytes`と`max_recoveries`には正準typed setterがない。この二上限はruntime unitで固定し、通常MIR source surfaceへの追加は新operation identityの設計を要するため、G4では隠し設定を増やさずdocumented boundaryとする。

