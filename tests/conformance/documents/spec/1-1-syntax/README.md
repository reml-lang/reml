# 1.1 構文サンプルセット

最新の一括導入の検証では、[use_nested.reml](use_nested.reml) がドット表記で型検査を通り、公開MIRとネイティブLLVM AOTの両方で42を返した。`use_nested_rustcap.reml` は旧frontend向けの入力を保存したもので、2026-10-30の構文拒否の記録はF08から確認できる。その他の確認範囲は、以下のSRR記録と実行台帳を参照する。

## 2026-12-11 の反復例

| 例 | 確認する動作 |
| --- | --- |
| [for_range.reml](../../../../../compiler/frontend/tests/regression/documents/1-1-syntax/for_range.reml) | 整数の半開区間を走査する。 |
| [loop_value.reml](../../../../../compiler/frontend/tests/regression/documents/1-1-syntax/loop_value.reml) | `break` の値を後続の処理で使う。 |
| [while_let.reml](../../../../../compiler/frontend/tests/regression/documents/1-1-syntax/while_let.reml) | 条件で照合と束縛を行い、不一致で終える。 |
| [for_iter.reml](../../../../../compiler/frontend/tests/regression/documents/1-1-syntax/for_iter.reml) | 遅延列の `Result` 要素を走査する。 |

すべて公開 MIR と macOS arm64 の LLVM AOT で42を返す。各例の他の実行経路は実行記録に記載する。 反復構文の実行記録

## 2026-10-30: 文末例の確認

[statement_terminators.reml](statement_terminators.reml)は、[仕様B.3](../../../../../spec/source/source-text.md#b3-文の終端セミコロンと改行)の最初のコードブロックと同一の例である。改行と明示セミコロンによる区切りを併用し、`main`の返値は6を期待する。

- 同じHEADからビルドしたfrontendで構文・型検査を行い、診断0件でMIRを生成した。
- 同じHEADからビルドした補助`reml_mir_run`で終了コード6、標準出力・標準エラーなしを確認した。
- 記録は`SRR-20261030-07`。バイナリ・入力・MIRのSHA、引数、実行結果は`reports/spec-readability-revision/SRR-20261030-07/runtime/`に保存している。
- 公開`reml run`、AOT/JIT、全targetを確認した結果ではない。行頭演算子やcallの改行境界はF23で未解決として扱う。

## 2026-10-30: 関数宣言の確認

- [function_module_owner.reml](function_module_owner.reml)は、module headerと単純名の関数宣言を使う。仕様B.4の宣言に検証用mainを加え、構文・型/MIRの診断0件、補助MIRの終了42・出力なしを確認した。
- 記録は`SRR-20261030-08`。前回07と同じHEAD・バイナリで確認し、`reports/spec-readability-revision/SRR-20261030-08/runtime/`へ入力/MIR/SHA/引数/結果を保存している。

## 2026-10-30: 型・traitとアクティブパターンの確認

- [trait_and_inherent.reml](trait_and_inherent.reml)は、B.4のtrait宣言と同一moduleのADTに対する固有implへmainを加えた例である。`render(42)`は数値の書式化ではなく型名`"Int64"`を返し、`Counter(42).current()`は42を返す。構文・型/MIRの診断0件と、補助MIRの終了42・出力なしを確認した。
- [active_patterns.reml](active_patterns.reml)は、B.4の部分/完全パターンへ適用例とmainを加えている。正の42を取り出し、負の入力は0へ進み、完全パターンで合計42を受け取る。構文・型/MIRの診断0件と、補助MIRの終了42・出力なしを確認した。
- 記録は`SRR-20261030-09`。同じHEAD・frontend・runnerを使用し、source/MIR/SHA/引数/結果を`reports/spec-readability-revision/SRR-20261030-09/`へ保存した。初期比較で失敗したニュータイプの分解はF29、補助関数経由の戻り値判定と効果検査の差はF31に残している。FFIは構文・型のみを比較し、外部関数を実行していない。
- package結合、公開CLI、AOT/JIT、全targetの実行を確認した結果ではない。

## 2026-10-30: 実験的な再開契約の確認

[effect_resume_contract.reml](effect_resume_contract.reml)は、[B.5](../../../../../spec/control/effects.md#b5-効果宣言とハンドラ構文実験段階)の確認例と同一である。local効果なので環境のI/O権限を要求せず、frontendでは`--experimental-effects`を指定する。

- 仕様の期待値は42。perform地点へ40を渡し、再開先が返す41を操作節が受け取り、さらに1を加える。
- 同じHEADのfrontendでは構文・型の診断0、MIR生成を確認した。補助MIRでは**41を返し、期待値と不一致**だった。期待値を41へ変更して成功扱いにはしていない。
- 継続への復帰と複数回resume入力の差はF32、未知operation・handler証明はF33、realm/grantはF34、別形のhandler入力が実行前のallocation契約digest検査で拒否される差はF35へ引き継ぐ。
- 記録は`SRR-20261030-10`の`final-probe/`と`runtime/`。公開CLI、AOT/JIT、全targetを確認した結果ではない。既存の`effect_handler.reml`は履歴であり、今回のfrontendではトップレベル式とstageの診断が出る。

2026-12-02の追試では、同じファイルを `--experimental-effects` 付きの公開MIRとDarwin arm64 LLVM AOTで実行し、どちらも42を返した。同じ継続を二回再開する対照では `effects.handler.invalid_resume` を確認した。 公開実行の検証記録

## 2026-10-30: 属性とfeature条件の確認

- [attributes_basic.reml](attributes_basic.reml)は、B.6の`@pure`・`@no_panic`・`@inline("always")`の宣言へmainを加えている。構文・型の診断0、MIRの属性保持と補助MIRの終了42・出力なしを確認した。LLVMのinline化や性能の測定はしていない。
- [cfg_features.reml](cfg_features.reml)は、B.6のfeature条件例と同一である。`gpu_accel`が明示集合にない場合は40、ある場合は42を返す。frontendで`REML_TARGET_FEATURES`を空/`gpu_accel`として比較し、採用された関数とcfg provenance、補助MIRの終了40/42・出力なしを確認した。
- 記録は`SRR-20261030-11`。source/MIR/SHA/引数/環境指定/結果を`final-probe/`と`runtime/`へ保存した。native宣言は型・属性・採否までの比較であり、機械語・intrinsic・FFIを実行していない。
- 指定targetと検出hostが異なるcfgの採否はF36、native例の前提とactive/prunedの検証範囲はF37で追跡する。プラグインのinstall・verifyや外部packageの導入は実施していない。
- 以前の本文に対応する`sec_b_6.reml`・`sec_section-a.reml`・`sec_section-b.reml`は履歴fixtureとして保持する。更新した導入例は`attributes_basic.reml`、nativeの宣言断片は今回の`final-probe/`を確認範囲の根拠とする。

## 2026-10-30: 型付き実行グラフの確認

[execution_graph.reml](execution_graph.reml)は、B.8のPlan importとpipeline宣言に、ResourceLimits import・実行設定・mainを加えた例である。設定のconstructorは`ExecutionStrategy::Serial`などと型名を明示する。

- 構文・型の診断0、MIRの`reml.execution-graph/1`にUnit→Int、source/sinkの2 nodeとdata edgeを確認した。更新前のdotted API表記とmodule alias表記は、位置由来ID/Spanを除いた同じgraphになった。
- 補助MIRで終了42・stdout/stderr空を確認した。同じ設定を用いる動的builderの対照も42、node失敗入力はmainのErr枝の1だった。
- 設定record内へconstructorなどの式を直接置く入力は、型検査後にnested field_accessの評価で失敗した。同じ値を先に束縛した形との両方をF38へ保存し、先行束縛を言語上の必須規則にはしていない。
- 記録は`SRR-20261030-12`の`probe/`・`final-probe/`・`runtime/`。公開CLI、AOT/JIT、資源cleanupの全経路、全target、embeddingの位置投影、template操作全体を検証した結果ではない。
- 既存runtime_smokeのgraph例は、未修飾constructorの未解決と、型名を補った後のrecord内lowering失敗を記録している。本タスクで元の失敗を消す書換えは行っていない。

## 式・引数・パターンの確認例（2026-10-30）

1.1 C.1〜C.3の本文に対応する例と、評価順の不適合を再現する例を分けて保存する。

| 例 | 仕様上の結果 | 2026-10-30の確認 |
| --- | --- | --- |
| [expression_block.reml](expression_block.reml) | 内側のブロックから3を束縛し、mainも3を返す | 構文・型0、補助MIRで3、stdout/stderr空 |
| [call_arguments.reml](call_arguments.reml) | 各呼出しは6、mainは合計18 | 構文・型0、補助MIRで18、stdout/stderr空 |
| [match_patterns.reml](../../../../compatibility/documents/1-1-syntax/match_patterns.reml) | 先頭22とrange分岐20の合計42 | 構文・型0、補助MIRで42、stdout/stderr空 |
| [named_argument_order.reml](../../../../compatibility/documents/1-1-syntax/named_argument_order.reml) | mainは12、stdoutは`2\n1\n` | 構文・型0、補助MIRは12だがstdoutは`1\n2\n`。F40の未修正差 |

記録は`SRR-20261030-13`の`probe/`・`final-probe/`・`runtime/`に保存する。引数の値が一致することだけでは評価順の保証を検証できないため、最後の例は出力も照合する。成功した例に置き換えて差を隠さず、本文の記述順の保証を維持する。

sliceの空/非空、整数rangeの上限を含む/含まない、guardのfalseによる次のアームへの移行、対象式の一度の評価、採用しないアーム本体を実行しない対照も確認した。文字rangeの拒否、空のfn本体の解析、混在引数の割当てはF41〜F43へ、bindingとactive patternの既知差はF26/F31へ引き継ぐ。公開CLI/AOT/JIT/全target、全パターンの組合せ・proof・効果契約を検証した結果ではない。

## 制御構文・lambdaの確認例（2026-10-30）

1.1 C.4〜C.5の例を、言語の期待結果と実装の観測結果を分けて保存する。

| 例 | 仕様上の結果 | 補助MIRでの観測 |
| --- | --- | --- |
| [control_if.reml](control_if.reml) | 2つの正式なif形式で40 + 2 = 42 | 42、stdout/stderr空 |
| [control_match.reml](control_match.reml) | 404のメッセージを選びmainは42 | 42、stdout/stderr空 |
| [match_alias.reml](match_alias.reml) | wholeはSome全体、innerを返して42 | 42、stdout/stderr空 |
| [for_sum.reml](for_sum.reml) | 合計42 | wireのforが未対応で実行前に終了2。F45 |
| [for_tuple_while.reml](for_tuple_while.reml) | 合計42から減らして0 | 同じwire拒否。whileまで実行した証拠ではない。F45 |
| [lambda_patterns.reml](lambda_patterns.reml) | tuple1個を分解して42 | leftの束縛が未解決で終了1。F47 |
| [lambda_capture.reml](../../../../compatibility/documents/1-1-syntax/lambda_capture.reml) | 外側のoffset 40を捕捉し、2を加えて42 | 42、stdout/stderr空 |

いずれも完全な入力として構文・型の診断0、MIR生成を確認した。`loop_contract`は本文の文脈依存の配置断片へ、slice引数・index・mainを加えた比較入力であり、要素数取得APIの対応完了やproof成立を示すものではない。元の失敗をscalarだけの例や単純引数へ置き換えて隠していない。

scalar while、通常のtyped/block lambda、条件付きreturn、shadowingの対照も実行した。一方、暗黙elseの型、lambda戻り値注釈の差をF44/F48、aliasとguardの段階説明をF49へ残す。mutable capture書換えとscope外名の拒否も観測したが、新しい所有・捕捉の許可規則は決めていない。

記録は`SRR-20261030-14`の`probe/`・`final-probe/`・`runtime/`。公開CLI/AOT/JIT/全target、停止性・functional correctnessのproof受理、すべてのpattern/captureの対応を検証した結果ではない。

## ブロック・非同期・送出の確認例（2026-10-30）

| 例 | 仕様上の結果・役割 | 2026-10-30の観測 |
| --- | --- | --- |
| [block_shadowing.reml](block_shadowing.reml) | 外側x=40と内側ブロック3の和43 | 型検査0、補助MIRは4。F50の未修正差 |
| [block_defer.reml](block_defer.reml) | 整数の末尾値2を得てから後始末し、2を返す | 型検査0、補助MIRは2、stdout/stderr空 |
| [async_syntax.reml](async_syntax.reml) | Futureを2つ登録し、join値の和42を返す形 | 型検査0、補助MIRはspawnの未処理effectで停止。F51 |
| [generator_values.reml](generator_values.reml) | Generator<Int>を返し40と2を送出する宣言 | 明示container注釈とbody Unitの比較で型拒否。F52 |

4ファイルとも1.1 C.6〜C.6.2のコードブロックと完全一致する。shadowingとgeneratorの期待を実装へ合わせず、不適合を再現する入力として保持する。async/yieldの補助runner結果と、1.6 §9が定める公開mir engineのExperimental unsupported/prelink gateは区別する。

deferはLIFOの出力、入れ子、return/Result伝播/panicでcleanup出力があることを対照で確認した。panic例は終了1とprogram panicの診断を伴う観測であり、正常な整数戻り値の成功例に数えない。外側varの更新は42、内側shadowingの復帰は不一致だった。generatorの注釈なし/内側lambda・async blockも比較し、外側の戻り値型へ漏れる差をF52へ記録した。

記録は`SRR-20261030-15`の`probe/`・`final-probe/`・`runtime/`。公開CLI/AOT/JIT/全target、取消し・budget・cleanup自身の失敗、schedulerの全挙動、generatorの送出/再開全体を検証した結果ではない。

## unsafe・native・伝播の確認例（2026-10-30）

| 例 | 役割 | 確認した範囲 |
| --- | --- | --- |
| [unsafe_boundary.reml](../../../../../compiler/frontend/tests/regression/documents/1-1-syntax/unsafe_boundary.reml) | unsafeの配置を示す元の関数例 | safe fnのままではmissing_effect。F27/F30の未修正差 |
| [native_inline_asm.reml](../../../../compatibility/documents/1-1-syntax/native_inline_asm.reml) | x86_64のrdtsc、UInt32のoutput2個、必要な宣言属性 | host aarch64ではcfg除去。本体の型/命令/backendの成功ではない |
| [native_llvm_ir.reml](../../../../compatibility/documents/1-1-syntax/native_llvm_ir.reml) | aarch64のInt32加算templateと仮引数 | Experimental grant付きで静的検査0・MIR生成。native未実行 |
| [native_inline_asm_macos.reml](native_inline_asm_macos.reml) | macOS arm64の汎用レジスタ間のInt64加算 | LLVM AOTで最適化0・2とも終了42。`--capability native.inline_asm` が必要 |
| [native_llvm_ir_macos.reml](native_llvm_ir_macos.reml) | macOS arm64の `add nsw i32` によるInt32加算 | LLVM AOTで最適化0・2とも終了42。`--capability native.llvm_ir` が必要 |
| [propagate_config.reml](../../../../compatibility/documents/1-1-syntax/propagate_config.reml) | ?の成功値をOkへ戻すread_configへ提供定義とmainを追加 | 成功42、読込失敗1、解析失敗2。補助MIRのstdout/stderr空 |

最初の3件は本文ブロックと完全一致する。propagate_configは本文のread_configを保持し、入力・解析を模した定義を補う。旧末尾の`parse_config(text)?`はConfigを返して型不一致となり、新しい`Ok(...)`との対照を保存した（F53）。

nativeの静的検査は`--effect-stage experimental`と、対応する`--runtime-capabilities native.inline_asm@experimental`または`native.llvm_ir@experimental`で実施した。除去されたx86例、activeなLLVM例、別のaarch64 asm対照を区別する。後者は元のx86命令・registerを検証する対照ではない。UInt32初期値literalのWarningは明示castの対照とともにF55へ残した。

?のoperand/container/error型/境界の不正入力は専用診断で拒否され、MIR未生成だった。OptionのTとUが異なる形、戻り値推論、内側lambda、成功後の続行と失敗時cleanupも比較した。複数Err payloadアームと部分Someによるcoverageの差はF54として元入力を保持し、単一Errアームの対照の成功で隠していない。

記録は`SRR-20261030-16`の`probe/`・`final-probe/`・`runtime/`。native/FFI、LLVM parser/verifier/object、公開CLI/AOT/JIT/全target、安全性proofと全payload coverageを検証した結果ではない。

## 評価順・短絡・演算子の確認例（2026-10-30）

| 例 | 仕様上の結果・役割 | 2026-10-30の観測 |
| --- | --- | --- |
| [call_evaluation_order.reml](call_evaluation_order.reml) | 関数値、第一引数、第二引数の順にcallee/first/secondを出力し42を返す | 型検査0、補助MIRはfirst/second/calleeの順で42。F56の未修正差 |
| [short_circuit.reml](../../../../compatibility/documents/1-1-syntax/short_circuit.reml) | falseのANDとtrueのORで右辺のゼロ除算を省略し42を返す | 型検査0、補助MIRは42、stdout/stderr空 |
| [pipe_values.reml](pipe_values.reml) | 名前付き引数へ第一引数を追加し、次のラムダへ41を渡して42を得る | 型検査0、補助MIRは42、stdout/stderr空 |
| [backward_pipe.reml](backward_pipe.reml) | 行末と行頭の `<\|` からラムダを渡して42を得る | 公開型検査0、MIRとLLVM AOTは42、stdout/stderr空 |

call_evaluation_orderとpipe_valuesは1.1 C.9/D.2の本文ブロックと完全一致する。最初の例は評価順の差を再現する入力として保持し、関数値を先行束縛する例へ置き換えていない。名前付き引数の記述順との差はF40へ追補した。

短絡の4条件、右辺の型・効果の拒否、Errを値として次段へ渡す例、?とpanicによるパイプの途中脱出・cleanupを別に比較した。占位`_`と非関数の右辺、不適合な第一引数、pure関数からの効果付きパイプも拒否を確認した。

べき乗の右結合と単項の結び付きを構文木で確認したが、補助MIRの整数`^`はXORとなった（F57）。代入を値の位置へ置いた入力の受理もF58へ保存した。失敗・未整合を実装側の結果へ合わせた仕様変更にはしていない。

記録は`SRR-20261030-17`の`probe/`・`final-probe/`・`runtime/`。補助runnerの比較であり、公開CLI/AOT/JIT/全target、数値型全般・オーバーフロー・トレイトdispatch全体の適合を検証した結果ではない。

## リテラル・ADTの確認例（2026-10-30）

| 例 | 仕様上の結果・役割 | 2026-10-30の観測 |
| --- | --- | --- |
| [literal_values.reml](literal_values.reml) | Point aliasとxを定義し、tuple/record/typed record/arrayから値を取って42 | 型検査0、補助MIRは42、stdout/stderr空 |
| [array_values.reml](array_values.reml) | 既定型、固定長注釈、空配列の要素型を示して42 | 型検査0、補助MIRは42。長さ・型区別の全適合の証拠ではない |
| [adt_values.reml](adt_values.reml) | Userへrecord1個を渡し、標準OptionのSome(42)から42を取り出す | 型検査0、補助MIRは42、stdout/stderr空 |
| [constructor_values.reml](../../../../compatibility/documents/1-1-syntax/constructor_values.reml) | Someを別の束縛へ入れて呼び、42を取り出す | 型検査0、補助MIRはnot callableで停止。F62の未修正差 |

最初の3件は1.1 E.1/E.1.3/E.2の本文ブロックと完全一致する。旧例の値・型を保ち、省略されていたPoint/xとmainを補った。Some/Noneは標準Optionを使い、module直下のmatchをmainへ置いた。constructor_valuesは規則との不一致を再現する入力として保持する。

tuple/record/arrayの記述順、ASCII/非ASCII record名、末尾カンマ・punningを比較し、1要素tuple・旧recordの=・重複field・不整合型・constructor arityの拒否も確認した。未宣言の型名、固定長N・sliceとの受渡し、空配列の注釈、第一級constructor、ADTのproduction差はF59〜F63へ記録した。

record payload内の追加castは補助MIRのnested as_castで停止し、元のliteral36は動作した。失敗対照を保存し、castの禁止や必須化で差を隠していない。MIR JSONの整数1は実際の出力断片へ、native record/Charのpayloadはheaderとbackendの評価→格納経路へ照合した。

記録は`SRR-20261030-18`の`probe/`・`final-probe/`・`runtime/`・`manual/`。native ABI/objectの実行、公開CLI/AOT/JIT/全target、未確定record identity・所有権・全containerの適合を検証した結果ではない。

## 総合例の確認（2026-10-30）

[syntax_overview.reml](syntax_overview.reml)は1.1 Gの本文と完全一致する。module束縛のsep/r、join3、標準Text/Iterのパイプ、再帰ADT、負号、abs、mainを含む。仕様上は文字列`1, 2, 3`、変換結果数3、ADT評価38、absの4を確認して42を返す。foldはResultの成功/失敗を分けず全要素を数え、数値合計や成功件数の例ではない。

frontendは型検査0・MIR生成。補助MIRはstd.text.convert.parse_intの明示unsupportedで終了2となり、mainの42へ達していない。parseを除いた別入力のsplit/map/foldは3、join3とADT/負号/absの独立した比較は42だった。部分対照だけを完全入力の実行成功へ読み替えない。

旧[sec_g.reml](../../../../compatibility/documents/1-1-syntax/sec_g.reml)は履歴として保持する。未定義のsplit/map/fold、1引数fold lambda、identityのnegateを含む旧入力と、正準API・2引数fold・-xへ訂正した入力を比較した。本文と一致する現行の確認用ファイルはsyntax_overviewである。

記録は`SRR-20261030-19`の`probe/`・`final-probe/`・`runtime/`・`manual/`。F64は例の同期、F65はAPI/engine境界として追跡する。native/AOT/JIT/公開CLI/gateや全targetを実行した結果ではない。P80 maintenanceの完了laneを補助runnerへ外挿していない。

## 以前の保守方針（履歴）

Chapter 1 の仕様で参照している Reml コード例を `.reml` ファイルとして切り出し、`reml_frontend` で監査できるようにした。Phase 2-8 では次の方針でメンテナンスする。

- `use_nested.reml` / `effect_handler.reml` などは仕様本文と 1:1 で対応する**正準サンプル**。脚注から直接リンクし、`reports/spec-audit/ch1/` のログと突き合わせて状態を記録する。
- `*_rustcap.reml` は Phase 2-7 以前のフォールバックとして履歴保管のみを行う。Rust Frontend + Streaming ランナーで正準サンプルが受理できるため、監査ベースラインやチェックリストでは使用しない。
- 検証は `cargo run --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend -- --emit-diagnostics <sample> --emit-typeck-debug reports/spec-audit/ch1/<sample>-YYYYMMDD-typeck.json` を基本とし、必要に応じて `--emit-ast` や `--emit-impl-registry` を追加する。`typeck` JSON に `schema_version = "3.0.0-alpha"`、`stage_trace`、`used_impls` が含まれていることを確認し、コマンドと結果を `reports/spec-audit/summary.md` に追記する。
- 新しいコード片を仕様に追加する際は、ここへも `.reml` を追加し、`docs/reference/project/code-style-guide.md` §8 のチェックリストを更新する。
- `module_parser` の再実装に関わるサンプル（`use_nested.reml`, `effect_handler.reml`, `block_scope.reml` など）は `cargo test --manifest-path compiler/frontend/Cargo.toml parser::module -- --nocapture` の結果と紐付け、`reports/spec-audit/ch1/module_parser-YYYYMMDD-parser-tests.md` / `module_parser-YYYYMMDD-dualwrite.md` に保存する。ログには `SYNTAX-002/module_parser` を記録する。

## Streaming 経由での再検証（W38 追加）

- Streaming Runner で再検証する際は `cargo test --manifest-path compiler/frontend/Cargo.toml streaming_metrics -- --nocapture` を正規ルートとし、ログを `reports/spec-audit/ch1/streaming_metrics-YYYYMMDD-log.md` へ保存する。`CI_RUN_ID` と `git rev-parse HEAD` をヘッダに記載する。
- `use_nested.reml` / `effect_handler.reml` については Streaming 実行後の診断結果を `reports/spec-audit/ch1/streaming_use_nested-YYYYMMDD-diagnostics.json`、`streaming_effect_handler-YYYYMMDD-diagnostics.json` に分けて格納し、同名ファイルを `reports/spec-audit/ch2/streaming/` に複製する。サンプルごとに `mode = streaming`、`ci_run_id`、`git_rev` を JSON に含める。
- `docs/spec/1-1-syntax.md` の監査ノートと `docs/reference/project/code-style-guide.md` のチェックリストは Streaming 実行がグリーンであることを前提にし、フォールバック（`*_rustcap.reml`）の復帰条件は Streaming/Cargo 実行がいずれか失敗した場合のみとする。
- CLI でストリーミング経路を検証する場合は `cargo run --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend -- --emit-diagnostics tests/conformance/documents/spec/1-1-syntax/<sample>.reml --stream chunk=<bytes> --emit-typeck-debug reports/spec-audit/ch1/<sample>-YYYYMMDD-typeck.json` を用い、生成された `streaming_<sample>-YYYYMMDD-diagnostics.json` と `typeck` JSON を `reports/spec-audit/ch1/2025-11-17-syntax-samples.md#2025-11-21-streaming-監査` に追記する。

## 監査ログと Trace Coverage（W39 追加）

- `scripts/poc_dualwrite_compare.sh effect_handler --trace` を正規ルートとして `syntax:expr::<kind>` 系のトレースを取得し、`reports/spec-audit/ch1/effect_handler-YYYYMMDD-trace.md` / `block_scope-YYYYMMDD-trace.md` などに保存する。`--trace` を併用すると `FrontendDiagnostic.extensions.trace_ids` に紐付いたイベントだけを抽出でき、`reports/spec-audit/ch1/trace-coverage-YYYYMMDD.md` へ CLI コマンド／`CI_RUN_ID`／`git rev-parse HEAD` と合わせて記録する。
- `trace-coverage-YYYYMMDD.md` では `Trace coverage >= 4`（handle / perform / resume / block の 4 系統）を満たしているかを確認し、結果を `SYNTAX-003` として記録する。
- `trace_id` には `syntax:expr::<kind>` / `syntax:effect::<kind>` / `syntax:handler::<name>` / `syntax:operation::resume` を使う。既存ログを更新する際は `trace_ids` 配列と一緒に差分メモへもリンクする。
