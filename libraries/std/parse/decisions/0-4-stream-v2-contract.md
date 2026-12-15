# Stream v2 contract

現在の対応範囲は仕様・API 参照資料を優先します。

作成日時: 2026-08-30 08:45 JST

状態: `PH3 S3.1–S3.5 pass / opt-in bounded stream v2`

schema: `reml.std-parse-stream/2`

semantics owner: `libraries/std/parse/plan/src/stream.rs`

## 1. 適用範囲

stream v2は、v1の`open → finished | cancelled | failed`という一方向lifecycleを維持しながら、入力総量に比例しないretained window、early completion、lossless rest、feeder error、backpressureを追加する。parser semanticsは`reml_parse_plan`だけが所有し、runtime FFI、MIR、native AOT adapterは状態やwatermarkを独自計算しない。

v2はopt-in capabilityである。v1 symbol / contractを置換せず、v2未対応planを暗黙にbatch実行したり、入力全体を保持してsuccessを返したりしない。未対応planはsession作成時にstable capability diagnosticでfail closedにする。

PH3 close時点のproduction認定範囲はfinite literal / take、fixed-width discard repeat、有限最大幅を静的計算できるchoice / `attempt`、bounded recovery、line endingである。これはall-purpose resumable parser continuationの認定ではない。未認定nodeは引き続きopen時にfail closedとなる。

## 2. offset model

| name | type / unit | invariant |
| --- | --- | --- |
| `received_end` | absolute byte offset、`u64` | feedを受理するたび単調増加 |
| `buffer_start` | absolute byte offset、`u64` | retained buffer先頭。単調増加 |
| `buffer_end` | absolute byte offset、`u64` | `buffer_start + retained_len == received_end` |
| local offset | retained buffer内`usize` | `absolute - buffer_start`をchecked変換 |
| `commit_watermark` | absolute byte offset、`u64` | parserが将来backtrackしないことを確定した上限。単調増加 |
| `reclaim_watermark` | absolute byte offset、`u64` | 実際に破棄してよい上限。`buffer_start <= reclaim <= commit <= received_end` |

public result、diagnostic、token、CSTのspanはabsolute byte offsetを使う。local offsetをABI外へ露出しない。`u64`から既存`usize` evaluatorへ変換できない場合は`parse.stream.offset_overflow`で停止し、wrapやsaturating successを禁止する。

## 3. retention roots

reclaim watermarkは次のlive rootの最小absolute offsetである。rootがなければcommit watermarkと等しい。

1. choice / `attempt`のlive checkpointとbacktrack start
2. 未完了token、split UTF-8 sequence、binary primitive / bounded frameの開始位置
3. recovery scan startと未確定diagnostic primary / secondary spanの最小位置
4. parser continuationが参照する入力slice
5. callerへまだ移譲していないtoken / CST borrow
6. early completion後にcallerへ返すrestの開始位置

commit watermarkは「backtrackしない位置」、reclaim watermarkは「全live borrowを含めて解放可能な位置」であり、同一視しない。cut / committed successはcommit watermarkを進めるが、live token / CST / diagnostic borrowがあればreclaimは進めない。

借用結果はgenerationを持つ。reclaimまたは次のresumeでgenerationが変わった後のborrow accessは`parse.stream.stale_borrow`でfail closedになる。production v2の既定resultはownedであり、borrowed token / CST viewとzero-copy feedはexperimental capabilityとして別に昇格する。

## 4. buffer、chunk、backpressure

- 既定configured windowは8 MiB、許容overheadは64 KiBとする。
- `max_pending_chunk_bytes`は64 KiBを既定とし、単一feedが超える場合はchunkを消費せず`backpressure`を返す。
- retained windowとは独立にlogical input総量上限を必須とし、既定1 TiB、fixture / deploymentごとに縮小可能とする。超過はchunkを受理せず`parse.stream.total_input_exceeded`でterminal failureにする。
- feed前にreclaim可能prefixを破棄し、受理後retained bytesが`configured_window + 64 KiB`を超えないことを保証する。
- live rootによりreclaim不能でwindowが不足する場合、silent growthやbatch fallbackを行わず`parse.stream.reclaim_blocked` resource diagnosticでterminal failureにする。
- empty feedは合法で、offset / watermark / generationを変えない。busy loop防止のためprogress metricへ`empty_feed_count`を記録する。
- copied feedを既定とし、受理したbyteの所有権はsessionへ移る。caller bufferはfeed復帰後に再利用できる。

## 5. transitionとoutcome

| operation | open時 | terminal時 |
| --- | --- | --- |
| `feed(chunk)` | `need_more | complete | backpressure | failed` | `terminal_state` error |
| `finish()` | `complete | failed`。EOFを一度だけ注入 | `terminal_state` error |
| `cancel()` | 1 observation step以内に`cancelled`、buffer / continuation解放 | `terminal_state` error |
| `feeder_error(code)` | `parse.stream.feeder_error`を持つ`failed` | `terminal_state` error |

`NeedMore`はparser continuationが入力不足だけを理由に停止した場合に限る。確定failureを`NeedMore`へ変換しない。`finish`後のincomplete token / UTF-8 / binary frameはそれぞれstable lexical / binary diagnosticを返す。

root parserがEOFを要求せず確定successした場合、sessionはfeed中にearly `complete`へ遷移できる。result offsetまでをconsumed prefix、同じfeedに残るsuffixをowned `rest`として返す。restはbyte-identicalかつ順序不変で、callerが次sessionへ渡せる。text restも内部表現はbytesとし、UTF-8 validationを新session側で行う。

## 6. diagnostic excerpt

破棄済みsourceをspanが指す場合もabsolute spanは維持する。source excerptは次のいずれかを明示する。

- `available`: retained window内から最大256 bytesをcopy
- `snapshot`: discard前に最大256 bytesをowned copy
- `unavailable`: policyまたはbudgetにより保存しない

excerpt不在を空文字列と偽装しない。diagnostic snapshotの合計は`max_diagnostic_excerpt_bytes`で制限し、既定64 KiBとする。上限到達後もspan / code / orderは維持し、excerptだけ`unavailable`にする。

## 7. parser continuationとstreamability

v2 sessionはplan verifierが生成するstreamability reportを要求する。reportは`streamable | bounded(window) | unsupported(reason)`のいずれかで、少なくとも次を含む。

- nodeごとの最大lookbehind / token retention
- unbounded `attempt` / choice / recovery scanの有無
- callback / predicateがfeed境界をまたぐ場合の継続可否
- result / CSTがinput sliceをborrowするか
- EOF requirementとearly completion可否

`unsupported`またはrequired boundがconfigured windowを超えるplanはopen時に拒否する。実行中の実測がreportを超えた場合は`parse.stream.bound_contract_violated`で停止し、reportを信頼してunsafe reclaimしない。

bounded evaluatorを再評価する実装では、各feedのstepをsession累積値へ加算する。`max_steps`はfeedごとの上限ではなくsession全体の上限であり、小分けfeedで回避できない。

## 8. text / bytes境界

- textはUTF-8 code pointの任意byte位置でsplitできる。最大3 trailing bytesをincomplete scalar rootとして保持する。
- CRLF、grapheme、normalizationをchunk境界で変更しない。offsetは常にsource bytes基準である。
- bytesは任意位置でsplitできる。multi-byte integer、varint、length prefix、bounded frameの途中はNeedMore rootとなる。
- half-closeは`finish`と同義であり、追加feedを拒否する。

## 9. metrics

最低限、`received_bytes`、`consumed_bytes`、`buffer_start`、`retained_bytes`、`peak_retained_bytes`、`commit_watermark`、`reclaim_watermark`、`reclaimed_bytes`、`reclaim_count`、`feed_count`、`empty_feed_count`、`backpressure_count`、`resume_count`、`early_complete`、`rest_bytes`、`cancel_observation_steps`を保存する。

output / CST retentionとinput window retentionを別metricにし、結果自体が入力比例するparserでwindow leakを隠さない。

## 10. compatibilityとmigration

- v1 schema `reml.std-parse-stream/1`、既存FFI symbol、既存Reml operationのobservable resultを維持する。
- v2はversioned config / session / outcome ABIでopt-inする。v1 continuationをv2 APIへ、またはその逆へ渡すと`parse.stream.abi_version_mismatch`になる。
- v1 fixtureは変更後も全件再実行する。
- v2を既定化するのはMIR / native AOT parity、1 GiB fixture、all-split property、resource / sanitizer gate、migration judgmentがpassした後だけとする。

## 11. mandatory fixture

| fixture | schedules | oracle / expected |
| --- | --- | --- |
| 1 GiB logical text discard | 1 byte境界、64 KiB固定、seeded random | batch logical countと一致、peak retained <= 8 MiB + 64 KiB |
| 1 GiB logical binary frames | 1 byte prefix split、64 KiB固定、seeded random | frame count / checksum一致、同retained上限 |
| split UTF-8 / CRLF | every split | batch value / span / diagnostic一致 |
| early literal success + suffix | every split | consumed prefixとrestの連結が原入力とbyte-identical |
| committed choice / attempt | adversarial prefix | unsafe reclaim 0、bound超過はstable failure |
| recovery / diagnostic discard | before / at / after span | absolute span不変、excerpt policy明示 |
| empty feed / half-close / cancel / feeder error | transition matrix全辺 | terminal reuse拒否、cancel 1 step |
| reclaim blocked | minimum window | silent growth 0、stable resource diagnostic |

1 GiB fixtureは1 GiBの物理fileをchecked-inせず、deterministic generatorとsource digest、logical byte count、checksumで再現する。

## 12. close条件

- contract machine manifestとRust validatorがdrift 0。
- fixture redでv1の保持上限または未対応diagnosticを確認してから実装する。
- 1 GiB logical text / binaryを3 scheduleで完走し、input window peakが8 MiB + 64 KiB以下。
- all-split、early success、rest、finish、cancel、feeder error、resource limitがMIR / native AOTで一致。
- v1 regression、fuzz、ASan / UBSan / LSan、performance / retained gateがpass。
- spec、guide、availability、judgmentが同じversion / capability境界を示す。
