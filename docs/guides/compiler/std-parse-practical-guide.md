# `std.parse` practical guide

更新日: 2026-08-29

このガイドは、`std.parse`を小さな文字列処理ではなく、設定言語、DSL、formatter、stream、binary protocolへ採用するためのcurrent APIと運用境界をまとめる。型と意味の正本は[`std.parse`仕様](../../../libraries/std/parse/reference.md)、機械可読surfaceの正本は`compiler/contracts/data/stdlib/v3/families/parse.json`である。

## 1. 実行経路を選ぶ

| 用途 | 入力 | 主なAPI | current availability |
|---|---|---|---|
| 小〜中規模text | `Str` | `run` | 下のgenerated matrixを適用 |
| 宣言lexer | `LexerSpec` + `Str` | `lexer_spec.decode` / `tokenize` | 下のgenerated matrixを適用 |
| token grammar | `LexerOutput` | `run_tokens` | 下のgenerated matrixを適用 |
| lossless tooling | `Str` | `cst.run_with_cst` | 下のgenerated matrixを適用 |
| bounded stream | text/bytes chunks | `stream.*` | 下のgenerated matrixを適用 |
| binary protocol | `Bytes` | `bytes.*` / `run_bytes` | 下のgenerated matrixを適用 |
| 調査・profile | text/bytes | `observe` / `observe_bytes` | 下のgenerated matrixを適用、opt-in |

次のblockはpublic E2E joinから生成され、contract testがbyte-identicalに検査する。CLI `reml engine inspect --output json`とLSPのcompletion / hoverも同じcontract projectionを使う。

<!-- BEGIN GENERATED STD.PARSE AVAILABILITY -->
schema: `reml.std.parse.availability/1`<br>
source SHA-256: `e6cd1a901894af5a26a01db70408af0f04b761ece944be7bea5e1f52cf3d4f03`<br>
operation count: `209`

| engine | status | evidence stage | coverage | reason code | tracking | fallback |
| --- | --- | --- | ---: | --- | --- | --- |
| `mir` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH1-PH6` | prohibited |
| `native_aot` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH1-PH6` | prohibited |
| `llvm_jit` | `supported` | `public_e2e` | 209 / 209 | `std.parse.availability.public_e2e_verified` | `PH7-J` | prohibited |
| `wasm` | `unsupported` | `public_e2e` | 4 / 209 | `target.wasm.partial_provider_coverage` | `PH7-W` | prohibited |
<!-- END GENERATED STD.PARSE AVAILABILITY -->

## 2. grammarの組み立て

primitiveは`string`、`item`、`satisfy`、`eof`、`position`を起点にし、`then`、`skip_l`、`skip_r`、`or`、`optional`、`many`、`sep_by`で合成する。失敗後に別alternativeへ戻す箇所だけ`attempt`を使い、確定後は`cut`/`commit`で不要なbacktrackを止める。rule名と`label`は診断contextとして利用者に見えるため、grammarの構造名を付ける。

JSON subset、expression、configurationの最小実行例はそれぞれ[json_subset.reml](../../../tests/examples/practical/std_parse/json_subset.reml)、[expression.reml](../../../tests/examples/practical/std_parse/expression.reml)、[config.reml](../../../tests/examples/practical/std_parse/config.reml)に置く。

## 3. lexerとtoken parser

規模のある言語は、文字ごとのparserを増やす前に宣言lexerを使う。selectionはlongest match、同長ならhigher priority、それでも同値ならambiguity errorである。main/trivia/hidden/named channel、mode push/pop/replace、Unicode property、nested mode、token/mode/pattern上限をspec検証時に確定する。

`LexerOutput`は原sourceをowned/shared carrierとして保持する。token parserのcheckpointはtoken indexだが、成功spanと診断は元sourceのUTF-8 byte offsetへ戻る。template modeの例は[template_lexer.reml](../../../tests/examples/practical/std_parse/template_lexer.reml)を参照する。

kind / lexeme / span / channelをまとめて必要とするときは`token_view_any` / `token_view_kind` / `token_view_lexeme`を使い、`TokenView`の各fieldを読む。namedでpureなdecoderを`token_decode`へ渡すと、owned token viewとdecoded valueを`TypedToken<T>`として同時に得られる。既存の`token_kind`等は`Str`だけを返す互換APIなので、新規のtoolingでruntime tagやraw slotを読む必要はない。例: [std-parse-typed-token-ph6-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-typed-token-ph6-smoke.reml)。

## 4. diagnosticsとrecovery

利用者向け処理では、文字列messageではなくstable code、severity、cause、primary/secondary span、expected、context、recovery actionを読む。`recover_until`等は値を返しても`recovered`をtrueにするため、成功値の有無だけでstrict successと判定しない。diagnostic、expected、context、recovery scanには必ず上限が適用され、超過は`parse.resource.*`でfail-closedになる。

例: [std-parse-structured-recovery-g7-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-structured-recovery-g7-smoke.reml)。

## 5. lossless CSTとownership

formatter/LSPは`run_with_cst`を使い、ASTだけからsourceを再構成しない。green treeはimmutableで、trivia、不正token、missing/syntheticを区別する。source由来tokenは元source sliceを参照し、synthetic textだけがowned textを持つ。handleはgeneration付きで、stale/double/cross-runtime useを拒否する。read-only red-tree facadeとrelative Green v2の内部基盤はoccurrence identity、suffix subtree共有、stale generation拒否を持つが、公開`std.parse.cst` APIではない。

内部canonical editはUTF-8 byte境界を検証し、invalid editではsource / generationを変更しない。relative line-local routeはfull oracle differential、adoption / latency / retained gateを通過し、tree・diagnostic・consumer cacheを同一generationへpublishする。

frontend LSPでは`initializationOptions.reml.incrementalCst: true`を指定した場合だけexperimental routeを利用できる。`didChange`のUTF-16 rangeをvalidated byte editへ変換し、semantic-token / document formatter cacheをgeneration単位で無効化する。parser diagnosticはfull parser oracleから再生成する。通常利用と公開`std.parse` APIでは引き続きfull reparseが正準である。

例: [cst_lossless.reml](../../../tests/examples/practical/std_parse/cst_lossless.reml)。

## 6. grammar analysis

serialized parser planは、実行前に`reml_parse_analyze --pretty plan.json`で検査できる。report schemaは`reml.std-parse-grammar-analysis/1`で、各nodeのnullable、最低消費、成功可能性、FIRSTと、cycle / nullable repeat / choice overlap / common prefix / attempt hotspot findingを返す。

`unknown`は成功判定ではない。named / opaque callbackや未認定nodeを含む場合は理由codeを確認し、手作業でsafeと仮定してpredictive optimizationを有効化しない。LSP clientはexperimental `reml/parseAnalyze`を利用でき、CLIと同じrule ID、severity、source mapを受け取る。

## 7. streamingとbinary

初回リリースの標準経路は `std.parse.stream` のv1。初期チャンクが最後なら `feeder(chunk, true)` を使う。複数のチャンクを渡す場合は、`resume` で入力を追加し、最後に `finish` を呼ぶ。文法で読み切れない余りがあれば、終端評価でその先頭に診断が出る。v1は終端まで入力を保持する。既定の保持上限は8 MiB、最大は64 MiB。

状態はv1なら `state`、v2なら `state_v2` で照会する。例えば `Ok(StreamState.Failed(parsed))` では解析結果の診断を読み、`Err(StreamAccessError.WrongGeneration(expected, actual))` では呼び出した入口と渡した値の世代を確認できる。完了時には `Ok(StreamState.Complete(parsed, rest))` で解析結果と読み残しを取得する。 [状態照会の仕様](../../../libraries/std/parse/reference.md#124-設計補足)

opt-inのstream v2は、streamability検査に通ったplanだけでprefix reclaimを行う。finite text / bytes primitiveはearly completionとowned restを返し、bounded choice / `attempt`は最大候補幅までcheckpointを、bounded recoveryは同期点またはscan上限までretention rootを保持する。`line_ending`はCRLF途中、text parserはUTF-8 scalar途中のchunk分割を`NeedMore`として継続する。EOF付きfixed-width discard repeatは完了recordごとにcommit / reclaim watermarkを進める。必要windowが設定値を超える場合、chunkがpending上限を超える場合、reclaim不能、logical input総量超過は、それぞれopen拒否、0 byte acceptedのbackpressure、stable resource failureとして扱い、batch fallbackやbuffer自動拡張で隠さない。

実験的なv2は `config_v2` と `run_stream_v2` で選ぶ。`require_eof = false` を指定すると、文法の一致が確定した時点で完了し、余りを `rest_v2` で取得できる。末尾まで読み切りたい場合は `true` を指定する。初回チャンクで `backpressure` が返った場合も、継続を取得して小さく分割したチャンクを再送できる。チャンクをすべて供給しても入力待ちなら `finish_v2` を呼ぶ。 [末尾確認と初回チャンクの再送の実行例](../../../tests/examples/runtime_smoke/std-parse-stream-completion-smoke.reml)

公開経路は`config_v2`、`run_stream_v2`、`continuation_v2`、text / bytes別の`resume_v2` / `resume_bytes_v2`、`finish_v2` / `cancel_v2` / `feeder_error_v2`、outcome投影の`status_v2` / `to_result_v2` / `rest_v2` / byte metricsで構成する。成功`ParseResult.span`はabsolute byte offsetであり、prefix reclaim後も0へ戻らない。実行例は [std-parse-stream-v2-surface-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-stream-v2-surface-smoke.reml) を参照する。

discard済みsourceを診断spanが指す場合もabsolute spanは変えない。structured diagnosticの`extensions.stream_excerpt.state`は、現在のwindowからcopyした`available`、discard前snapshotからcopyした`snapshot`、予算またはpolicyで保存しない`unavailable`のいずれかになる。excerptは1件256 bytes、全体は`config_v2`の`max_diagnostic_excerpt_bytes`で制限されるため、ログ用途で入力全体が暗黙保持されることはない。

binary cursorはbyte offsetで、u8/u16/u32のBE/LE、byte range/take、remaining、length-prefixed bounded substreamに加え、signed 1/2/4/8-byte、wide unsigned、MSB/LSB bit fields/pattern、canonical varint/zigzag、magic、CRC32を提供する。長さとoffsetはchecked arithmetic、field上限超過とtruncated inputは別codeになる。

`Int`上限を越え得るunsigned値は`unsigned_wide` / `varint_wide`で`BinaryUInt`として受け取り、`bit_width`とcanonical `bytes_be`を検査する。wrapやsigned castはしない。varintの`max_bytes`は必ずprotocol上限に合わせ、bit parserはorderとpadding policyを明示する。stream v2ではこれらのprimitiveをevery-split batch oracleで認証済みである。例: [std-parse-binary-breadth-ph6-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-binary-breadth-ph6-smoke.reml)。

例: [std-parse-binary-tlv-g10-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-binary-tlv-g10-smoke.reml)。

## 8. complexityとresource budget

- compiled lexerは入力長に対するlinear scanを基本とする。曖昧規則、zero-width loop、到達不能modeは事前検証する。
- parser combinatorは`choice`/`attempt`配置によりbacktrackが増える。step、depth、backtrack、memo、AST/repeat、diagnostic、recovery scanを`ParseLimits`で制限する。
- CSTはsourceとnode/tokenを保持するためAST-onlyより大きい。巨大入力ではRSS budgetを先に測る。
- v1 streamのmemory上限はretained window + session管理overheadであり、入力全体より小さくしたい用途にはv1を採用しない。v2はstreamability認定済みplanに限り入力総量非依存のwindowを提供する。
- observationはplan dump/traceを確保するため通常経路より高コストである。常時有効化せず、reportの10,000 event capと機密性を守る。

## 9. Unicodeと位置

text cursorと公開spanはUTF-8 byte offset、lineは1-based、columnはUnicode scalarの1-basedである。CRLFは1改行として扱う。byte parserはUTF-8を仮定しない。token parserは元source byte spanを保持する。grapheme単位のUI位置が必要な場合は`std.text.unicode`側で変換する。

## 10. 移行とdeprecation

1. historicalな`Core.Parse`/`Platform.Parse`/`Interop.Parse`名は新規コードに使わず、canonical `std.parse`へ置換する。
2. character helperだけで巨大lexerを組んでいる場合、まず`LexerSpec`と`tokenize`へ字句層を分離し、その後`run_tokens`へ移す。
3. message文字列比較はstable diagnostic code比較へ移す。
4. runtime tag、numeric record slot、raw pointerを読むconsumerはpublic `ParseResult`/`CstOutput`/observation JSONへ移す。
5. 独自stream continuationは`std.parse.stream` lifecycleへ移し、terminal再利用を除去する。
6. binaryを`Str`へ仮変換する実装は`Bytes`/`run_bytes`へ移す。

既存aliasを削除する場合はeditionまたはmajor version境界、利用状況inventory、移行期間、構造化deprecation diagnosticを別judgmentで必要とする。G12ではaliasを無断削除せず、canonical新規利用先だけを固定する。

## 11. release前チェック

- grammar validationがpassし、unknown node/version/capabilityがsilent fallbackしない。
- valid/invalid/recovery corpusをMIRとnative AOTで実行し、値・span・diagnostic差分がない。
- 1 MiB級入力、diagnostic storm、全chunk split、truncated binaryをbudget付きで測る。
- lossless outputが元sourceをbyte-identicalに再現する。
- JIT/Wasmを使う場合はcurrent availabilityを再確認する。JITはsupported、Wasmは4 operationだけがcoveredであり、残るoperationをfallbackで補わない。

### 11.1 release example の正準セット

| 利用プロファイル | 公開source / 入力 | 認証する経路 | 境界 |
|---|---|---|---|
| batch text / recovery | [json_subset.reml](../../../tests/examples/practical/std_parse/json_subset.reml) / [std-parse-structured-recovery-g7-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-structured-recovery-g7-smoke.reml) | frontend → MIR / native AOT → result / diagnostic | public batch |
| long stream | [std-parse-stream-v2-surface-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-stream-v2-surface-smoke.reml) | public Stream v2 → MIR / native AOT → absolute span / rest / metrics | experimental opt-in |
| incremental editor | `initializationOptions.reml.incrementalCst: true` とLSP `didChange` | UTF-16 edit → relative Green v2 → full-parser diagnostic oracle | LSP-only experimental opt-in |
| typed token | [std-parse-typed-token-ph6-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-typed-token-ph6-smoke.reml) | frontend → MIR / native AOT / LLVM JIT → owned `TypedToken<T>` | public API |
| binary breadth | [std-parse-binary-breadth-ph6-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-binary-breadth-ph6-smoke.reml) | frontend → MIR / native AOT / LLVM JIT → wide / bit / varint result | public API |
| LLVM JIT | [json_subset.reml](../../../tests/examples/practical/std_parse/json_subset.reml) と上記public fixtures | frontend → ORC JIT → observable differential | 209 / 209 supported、fallback禁止 |
| Core Wasm | [std-parse-wasm-callback-free-ph7-smoke.reml](../../../tests/examples/runtime_smoke/std-parse-wasm-callback-free-ph7-smoke.reml) | callback-free portable provider → Core Wasm runner → native-normalized outcome | 4 / 209 covered、全体はunsupported |

このセットは「例が存在する」ことではなく、public sourceから対象engineの観測結果までをrelease gateで再実行するための正準入口である。Wasmは上記4 operationの証拠を残る205 operationへ外挿しない。
