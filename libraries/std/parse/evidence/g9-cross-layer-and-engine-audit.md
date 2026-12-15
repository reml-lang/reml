# RPPETH-G9 横断・engine監査 evidence

監査日時: `2026-08-25 22:17 JST`

## F014 std namespace constructor resolution

frontend typecheckerは、importされた`std.*` namespace aliasをrootに持つ純粋な修飾callをcanonical pathへ展開し、登録valueがなければ`language.scope.unresolved_ident`を返すようにした。

`streaming-missing-constructor.reml`は従来check exit 0の後MIRでrecord field errorとなっていたが、現在はcheck exit 1となり、`std.parse.stream.Feeder`と`std.parse.stream.StreamingConfig`の二つをcanonical名付きで拒否する。登録済み`run_stream`、`resume`、`DemandHint`、`StreamOutcome`のpositive testは引き続きpassする。

## F015 callback lowering

単純なrecord lambdaは`callback-record-lowering.reml`でunknown MIRなしにlowerできる。V12-E004ではnamed function `make_service`をparser mapへ渡し、interpreterの`MapFunction`とnested tuple access評価を通してnamed record `Service { name, settings }`を構築した。

一方、method chainの結果型だけに依存する複雑な無注釈lambdaはplaceholder bodyが`unknown`に残り得る。これは任意callback対応として一般修正せず、named callbackを正準教材形、expected-signature再推論を再開条件とするdocumented boundaryにした。

## spec・manifest・owner同期

- `Span`仕様をflatな`byte_start`等から、通常MIRが返す`{ start: Position, end: Position }`へ同期した。
- `then`、control 5種、Recovery 5種、CST、`sep_by`はcanonical stdlib manifest、frontend surface、interpreter dispatch、公開fixtureを照合した。
- Streaming constructor/lifecycle operationはmanifestにも公開value registryにもなく、F014の型検査拒否とG6 deferが一致する。
- `run_with_cst_shared`とCST FFI disposeはG5のownership再開条件を維持する。

## engine差分

V12-E004を同一sourceで投入した結果は次の通り。

| engine / target | result | classification |
| --- | --- | --- |
| MIR / portable | run/test exit 0、値oracle pass | supported public-e2e |
| AOT / native | exit 1、`backend.mir.literal.invalid` (`make_service` record) | unsupported at backend |
| LLVM JIT ORC / native | exit 2、`execution.jit.orc_unavailable` | engine unavailable |
| AOT / wasm32-unknown-unknown | exit 1、`execution.wasm.backend_failed`、原因は同じrecord literal | unsupported at backend |

fixed generated CST laneは既存close candidateのstageを維持し、E004の成功へ外挿しない。AOT/JIT/Wasmの差は空欄にせずroute matrixへ構造化した。

## 横断回帰

- route matrix: 68行、contracts全63件pass。
- frontend: 全test pass。parse binding、Streaming positive/negative、LSP UTF-16 edit・batch同値を含む。
- interpreter: 全36件pass。
- runtime: 通常test全件pass、doctest 1,052件pass・25件ignored。
- execution: unit 57件、CLI shell 29件、DAP 1件pass。
- fmt: contracts、frontend、interpreter、runtime、executionの5 crateを整形し、check相当を満たした。
- Clippy: 同5 crateの`--all-targets -- -D warnings`がpass。
- 公開CLI: control、Recovery、CST、E004を含む12 fixtureの`check`/MIR `run`と、fuzz success・E004の2 `test`がpass。
- negative: 未登録Streaming constructorはcheck exit 1、fuzz failureは同一seed・縮小結果でexit 1。

## build artifact cleanup

`cargo xtask clean-artifacts --dry-run`で83 crate root、target合計84.6 GBを確認し、通常cleanup後に再dry-runした。最終値は28.4 GB / 30 GBで追加pruneなしとなった。

- initial dry-run: `reports/build-artifacts/clean-artifacts-20260825-223222.log`
- cleanup: `reports/build-artifacts/clean-artifacts-20260825-223235.log`
- final dry-run: `reports/build-artifacts/clean-artifacts-20260825-223251.log`
