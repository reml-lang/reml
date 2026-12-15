# RPBR-V12 Technical review

査読日時: `2026-08-25 JST`  
判定: `pass / RPPETH同期済み`

`docs/spec/2-6-std-parse.md`、frontendの正準operation解決、interpreterのparser owner、runtime parser、CST ABI、LSP編集経路、68行のengine/evidence-stage matrix、公開CLI fixtureを照合しました。

RPPETHでは、仕様名`then_`を正準manifestの`std.parse.then`へalias解決し、control 5 operation、Recovery 5 action、`source-slice-lossless` CST、`fuzz_bytes` callback・shrink・artifact、`sep_by`を使うV12-E004を通常公開MIRへ接続しました。本文は値、次位置、`consumed`、`committed`、expected、diagnostic、FixIt、source sliceを同じ証拠へ同期しています。

同時に、証拠の外挿を避けました。Streamingの公開Feeder/Continuation ABIとshared CST handle lifecycleは再開条件付きdeferredです。LSPは不正UTF-16 rangeをfail closedにしましたが、編集後は全文再解析でありstable node identityを持ちません。V12-E004はMIRで成功する一方、native AOTはbackend unsupported、ORC JITはunavailableであり、engine同等化とは表現していません。複雑な無注釈method-chain callbackもdocumented boundaryです。

21単位を局所再開し、8章と分冊を再組立しました。書籍checker、公開CLI fixture、contracts/frontend/interpreter/runtime/executionの回帰、fmt、Clippyが合格しています。技術記述とcurrent evidenceが一致するため`pass`とします。

再開条件は、`std.parse`仕様、正準operation、MIR parser owner、Recovery/CST/Streaming ABI、LSP再解析方式、engine availability、またはV12教材manifestが変わった場合です。
