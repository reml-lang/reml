# RPDEH-G1 contract decisions

現在の対応範囲は仕様・API 参照資料を優先します。

判定日時: `2026-08-26 JST`  
判定: `pass`

## D001 shared graph owner

構文木とソース位置の抽出は `reml_syntax::parser::index_adapter`、ファイルごとの索引と依存グラフの検査は `reml_syntax`、ファイルの収集は `reml_analysis::project_architecture`、利用者への表示は `tools/reml` が担当する。IDE も同じ検査結果を利用する。

AST成功、partial recovery、failed、heuristicを別状態にする。公開architecture gateは`strict_parse=true`を既定とし、partial/failed/heuristicをpassへ黙って昇格しない。

## D002 architecture command

公開名は`reml architecture check --policy POLICY.json PROJECT_ROOT`、JSON schemaは`reml.architecture-policy/1`と`reml.architecture-report/1`とする。exit 0はpass、1はpolicy/graph violation、2はCLI/input/JSON decode errorである。

ruleはmoduleまたはlayer selectorを一つだけ持つ。複数denyが一致すればdenyを優先し、有効期限内のexact exceptionだけが当該edgeを解除する。unknown module、cycle、duplicate、unclassified、ambiguous layer、期限切れexceptionを安定codeで返す。

## D003 bounded measurement

公開名は`reml measure --scenario NAME ... -- RUN_OPTIONS SOURCE`、schemaは`reml.measurement-report/1`とする。既存`reml run --outcome-contract-version 2`をsubprocessで有界回数実行し、新engineを作らない。

warm-up上限10、sample上限100。exitと任意stdout SHA-256をcorrectness oracleとする。warm-upをpercentileから除外し、source/request/profile/artifact/engine/host/target identityが異なるsampleを同一seriesへ混ぜない。clockやresourceのunknown/not-applicableを0へ変換しない。

## D004 governed promotion

v1 request/decisionと独立binaryを保持する。新schema`reml.promotion-request/2`はunknownにclaim、impact、owner、recheck method、expiry、safe fallbackを、waiverにownerを追加する。期限切れ、空field、scope不一致はfail、十分に管理された未解消unknownはunknownのままとする。

公開名は`reml release verify REQUEST.json`とし、主CLIと互換binaryは同じ`verify_promotion_document`を呼ぶ。外部publish/deployは行わない。

## D005 evidence scope

書籍manifestには`evidence_scope`と`companion_evidence`を後方互換列として加える。語彙は最低限`pure-model`、`frontend-contract`、`public-execution`、`owner-tested`、`host-tested`、`integrated`とし、`runnable`だけからsystem integrationを推論しない。

## rollback

- architectureは新commandと新moduleを除けば既存index projectionを保持できる。
- measurementは既存run/outcome v2を変更せず削除可能なconsumerである。
- promotion v2はv1 parser/verifierとschemaを保持したまま無効化できる。
- command surfaceはExperimentalで導入し、stable commandのexit/outputを変更しない。
