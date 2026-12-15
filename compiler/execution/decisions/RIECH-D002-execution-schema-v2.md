# RIECH-D002 execution schema v2 migration

現在の対応範囲は仕様・API 参照資料を優先します。

判定日時: `2026-08-26 14:02 JST`  
判定: `accepted`

## 決定

既存の`ExecutionOutcome`と`ExecutionEngineDescriptor`を破壊的にfield追加してv2と呼ばない。v1型はcompat reader / projectionとして保持し、共有identity型を使うv2型を新設する。

### descriptor v2

`reml.execution.engine-descriptors/2`はengineごとに0件以上の`availability_problems`を持つ。problemは`phase`、`code`、`component`、`message`、sanitizedな`required` / `actual`を持つ。`support`と`run_supported`はproblem集合から導出し、手動で別判定しない。

v1投影は先頭problemのcode / messageを`unavailable_code` / `unavailable_reason`へ写す。異なるphaseをORC codeへ再分類しない。

### outcome v2

`reml.execution.outcome/2`は次を型付きで保持する。

- build engineとexecution host
- resolved target contract、artifact kind、entry model
- source / MIR / artifact / manifest identity
- request / execution profile / effective grant identity
- output capture policyとcomplete / truncated状態
- resource ceiling / observationとnot-applicable理由
- correlation ID、stage evidence reference

v1 outcomeはv2からlossy projectionできる。v1だけからv2 identityを推測せず、不在fieldは`unknown`にする。

## migration order

1. contracts型、schema、fixture、v1/v2 conversion。
2. engine inspect v2を追加し、既定切替前にv1 optionを保持する。
3. outcome file / event stream / test reportをv2へ接続する。
4. 書籍・guide・IDE consumerを移行する。
5. v1削除は別deprecation Gateで判断する。

## privacy

absolute source path、secret値、生pointer、host全環境をidentityへ含めない。logical IDとcontent digest、allowlistのcanonical digestを使う。
