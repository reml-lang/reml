# 1.3 効果と安全性の例

[仕様本文](../../../../../spec/control/effects.md)の改稿で確認した例と、既存の抽出断片を区別する。

| ファイル | 役割・期待結果 | 今回の確認範囲 |
| --- | --- | --- |
| [test_effect_boundary.reml](test_effect_boundary.reml) | A.0の完全例。二つの条件が真となりtestは成功する。終了型はUnitで、規範上はtest効果を持つ | 現行frontendの静的検査、開発用hidden harness生成、補助MIRで終了0。効果がdescriptorへ欠けるF83は未修正。公開reml testのgrant/profile適合は未検証 |
| [pure_identity.reml](../1-2-types-Inference/polymorphic_values.reml) | A.1の完全例。idをInt/Boolへ具体化しmainは42を返す | 現行frontendの静的検査と補助MIRで42。全一般化経路の証明ではない |
| [mutable_sum.reml](mutable_sum.reml) | A.2の `while` と局所再代入の例。`@pure` の集計関数と呼び出し元に `mut` 効果がなく、`main` は42を返す | 2026-12-06 JSTに公開型検査・MIR・LLVM AOTで確認 |
| [record_replacement.reml](record_replacement.reml) | A.2のrecord全体の置換。元の値は40を保ち、mainは42 | 静的検査と補助MIRで42。全RC/COW・所有権・最適化の証明ではない |
| [result_propagation.reml](../../../../compatibility/documents/1-1-syntax/propagate_config.reml) | A.3の入力取得・解析を模した完全例。mainは42、入力だけをmissing/invalidへ変えた対照は1/2 | 正確な公開例の静的検査/補助MIRと、二つの失敗対照で確認。実ファイルI/Oは行わない |
| [effect_annotation.reml](effect_annotation.reml) | A′の効果注釈の完全例。readyを1行出力しmainは42。notify/callerにioを保持 | 静的検査と補助MIRで確認。代数的効果flagの省略/off/onも別入力で比較。公開AOT/JITや全grantは未検証 |
| [pure_contract.reml](pure_contract.reml) | C導入の完全例。pureな恒等関数を呼び、mainは42を返す | 正確な公開入力の静的検査と補助MIRで42。全効果伝搬・全engineの適合ではない |
| [pure_contract_rejected.reml](pure_contract_rejected.reml) | C導入の拒否例。pureな関数内のprintlnによりeffects.purity.violatedを期待する | 正確な公開入力で同codeのerror、MIR未発行。実行しない |
| [sec_b.reml](../../../../../compiler/frontend/tests/regression/documents/1-3-effects-safety/sec_b.reml) | A.1の旧抽出断片。readLineの定義を含まないため、そのまま実行できる完全例ではない | 正確な既存ファイルは未解決名等で静的拒否。履歴資産として保持する |

`sec_d.reml`は旧readConfig/readFileの定義を省略した履歴断片で、今回の正確なファイルは未解決名・伝播operand等で拒否された。`sec_e.reml`のsum宣言は静的に受理されたが、mainを持つ完全例ではない。どちらも変更せず保持する。ほかの`sec_*.reml`は従来の抽出資産であり、今回変更・実行していない。後続の対象節で前提と役割を確認する。

A.0〜A.1の検証記録は`reports/spec-readability-revision/SRR-20261030-35/`、A.2〜A.3は`reports/spec-readability-revision/SRR-20261030-36/`、A′〜B.2は`reports/spec-readability-revision/SRR-20261030-37/`、C導入〜C.1は`reports/spec-readability-revision/SRR-20261030-39/`。規則と現行実装の差、次の作業は実行台帳を参照する。

C導入の旧属性併記例とprint/foldを使う旧pure例は、本文では役割別の表と上記の完全入力へ整理した。従来の抽出資産は保持し、本文と一致する現行例としては扱わない。C.1で参照する[featureの完全例](../1-1-syntax/cfg_features.reml)も正確な公開入力を検査し、明示featureなし/ありで補助MIRの40/42を確認した。これはGPU処理や全target対応の検証ではない。

C.3で参照する[active_patterns.reml](../1-1-syntax/active_patterns.reml)は既存の完全例で、正確な公開入力の静的検査と補助MIRで42を再確認した。別の対照では部分patternの一致42/不一致0を確認した。printlnを含むpure pattern/pure callerのtrace出力はF31の実装差の観測であり、規範上の受理例には数えない。C.2〜C.3の記録は`reports/spec-readability-revision/SRR-20261030-40/`を参照する。

D.1のputs宣言は構文を示す断片で、外部symbol/ownership/target等を補う必要がある。今回の正確な本文断片はffi.contract.symbol_missingでMIR未発行だった。symbol付きscalar extern等の21入力は静的対照だけで、外部関数は実行していない。D導入〜D.1の記録は`reports/spec-readability-revision/SRR-20261030-41/`を参照する。既存の抽出資産は変更・削除していない。

D.2のpopcountはintrinsicとtarget別配置を示す既存の宣言例で、xは仮本体である。今回、正確な[既存ASM例](../../../../compatibility/documents/1-1-syntax/native_inline_asm.reml)はhostのcfgで除去、[既存LLVM IR例](../../../../compatibility/documents/1-1-syntax/native_llvm_ir.reml)はgrant付きでMIRへ保存された。これらをbackend/機械語/算法の確認とはしない。D.2の26静的対照と参照・表示確認は`reports/spec-readability-revision/SRR-20261030-42/`。公開fixtureの追加・既存Remlファイルの変更はない。

D.3のdeferは、[defer_lifo.reml](defer_lifo.reml)を完全例として追加した。標準出力はbody・second・firstの順、mainは42。正確な公開ファイルの静的検査と補助MIRで確認した。既存の[block_defer.reml](../1-1-syntax/block_defer.reml)も戻り値2、出力なしを再確認した。元のFile.open/writeAll/closeは型・API定義を省いた構造説明の断片として本文に残し、単独実行例とはしない。未到達deferの実行はF91、後始末panicによる残処理停止と元の失敗の喪失はF92の対照であり、適合する挙動とは数えない。38静的・14補助実行と意味/表示/監査の記録は`reports/spec-readability-revision/SRR-20261030-43/`。実ファイル解放、RC順序、公開CLI/AOT/JIT、budget/取消し、raw pointer値は実行していない。

D.4.2〜D.4.3は7 raw memory APIのCopy/unsafeと返値、NULL昇格、address/spanの署名を49入力で静的に対照した。既存の[raw remaining smoke](../../../../examples/runtime_smoke/authoring-interop-raw-remaining-smoke.reml)も正確な公開ファイルでMIR保存を確認したが、今回raw値は実行していない。NULL・未整列・overlap・stale generation・書込み・native ABI/AOT/全targetの実行証拠ではない。usize表記の差はUIntだけを変えた対照で分離し、addr_ofの借用表示とaddr_of_mutの経路はF93へ保持した。既存のRemlファイルと本文の全20 fenceは変更していない。記録は`reports/spec-readability-revision/SRR-20261030-44/`を参照する。

D.4.4〜D.4.6は算術/cast・比較・RC名・memory.shared属性・GC名・未解決GPU profileを24入力で静的に対照した。元のruntime::register_root、Ptr<u8>とUInt8、同ID/異ID grantを分けて記録し、MIR保存を実行意味やproviderの存在とはしない。本文の全20 fenceと既存Remlファイルは不変。raw値・RC解放・スレッド・GPU/OS・GC root/barrierの実行は0。算術境界のF94と比較のF95、既存F13/F27/F34/F87/F93等を継続する。記録は`reports/spec-readability-revision/SRR-20261030-45/`を参照する。

E導入〜E.1では、5サブ効果・禁止属性・Future/awaitと将来構文・discardを25入力で静的に対照した。既存の[async_syntax.reml](../1-1-syntax/async_syntax.reml)は正確な公開入力でMIR保存を確認し、補助MIRの実行1回はexecution.mir.effect_unhandledのeffect.async.spawnで停止した。IO・schedulerの成功実行ではない。must_awaitのwarning付きMIRと明示破棄、純粋bodyのasyncでもio.asyncを保持する現状を分け、F96/F51/F79/F87等へ継続する。本文の20 fenceと既存Remlファイルは不変。記録は`reports/spec-readability-revision/SRR-20261030-46/`を参照する。

E.2導入〜E.2.1のState宣言は、元の宣言断片をそのまま静的に検査した。operationの入力/再開型、実験flag・metadata/profile、Stageと同ID/異ID・複数grantを29入力で対照し、未知realmの同名grant受理はF34の実装差へ保持した。初回の既定Stageによる拒否と、同じ6入力へStageだけ明示した対照を分けて保存している。handler・runtimeの実行は0、本文の20 fenceと既存Remlファイルは不変。記録は`reports/spec-readability-revision/SRR-20261030-47/`を参照する。

E.2.2〜E.2.3は残余集合・完全捕捉/forwarding/returnとpure・DSL許可を31入力で静的に対照した。通常call経由の捕捉と行、owner名/tag・通常callのDSL検査はF33/F79へ、操作の「純粋な戻り値」の適用先はF97へ保持している。最初の関数型3入力の型不一致と、明示fn型へ揃えた3対照を区別した。Int関数のDSL属性対照を公開型条件まで満たす成功例とはしない。runtime/正しさartifactの実行は0、本文の全20 fenceと既存Remlファイルは不変。記録は`reports/spec-readability-revision/SRR-20261030-48/`を参照する。

E.2.4〜E.2.5はID/Stage/grantと静的診断を20入力で対照し、補助MIR runnerを6回呼び出した。正確な公開[再開契約例](../1-1-syntax/effect_resume_contract.reml)は期待42/実測41、tail位置の対照は42。2 resumeを含むsourceの受理を、多重再開防御の成功としない。未処理操作・handler外resume・direct handlerのpreflight拒否は別に記録し、要求属性省略でcarrierが空になる差はF34へ保持した。全20 fenceと既存Remlファイルは不変。backend/native試験・公開AOT/JIT/mir dispatcherは実行していない。記録は`reports/spec-readability-revision/SRR-20261030-49/`を参照する。

E.2.6はタグ/Stage並び・入れ子と引数・旧記法を15入力で静的に対照し、補助MIRを5回、共有formatterのread-only stdinを2回試した。内側handlerは10/20、入れ子式は10。引数はleft→right→handlerで24、左のpanic対照はleftだけを出して停止した。表示4規則の優先/適用単位はF98、通知/LSPや再開の既存差はF28/F32等へ保持している。49の公開再開例42/41はsource SHAを照合して引き継ぎ、今回5回の実行へは数えない。元の全20 fenceとRemlファイルは不変。記録は`reports/spec-readability-revision/SRR-20261030-50/`を参照する。

E.2.7〜E.2.8の2表は、元からpseudocode分類の設計署名である。宣言内容を保持し、本文ではtextの言語ラベルと説明でReml入力例から区別した。原署名/operationと未閉包型/短い型名/通常task・最小realm入力を22件で静的に対照し、taskの初回3 path拒否とv5へ揃えた3受理を分けて保存した。FiberのT/提供/未join契約はF99、Io計画型・realmと個別権限・engineはF13/F34/F51/F87等へ継続。実fiber/IO・schedulerと全providerの実行は0。全20 fenceの本文と既存Remlファイルは保持した。P80 maintenanceを維持し、記録は`reports/spec-readability-revision/SRR-20261030-51/`を参照する。

F導入〜F.1は型統合・互換/移行mode・注釈と将来案を説明する範囲で、新しいReml例は追加していない。3モード×同一6入力と既定/alias/無効labelの22静的対照を`reports/spec-readability-revision/SRR-20261031-01/`へ保存した。型carrier/移行成果物はF100、注釈/動的calleeと効果伝播はF79、一般化はF77へ継続。公開fixture・全20 fence本文/言語ラベルは不変、旧artifact読取り/二重出力・runtime実行は未実施。

F.2〜F.3では本文例を追加せず、DSL属性/graph・manifest/拡張tagの22静的対照を`reports/spec-readability-revision/SRR-20261031-02/`へ保存した。初回Stage差、record fieldの構文拒否、colonに揃えた対照を分けて保持。元規範とE1303/E1304等を維持し、公開metadata・型/graph・要求の差はF22/F28/F34/F79/F87/F100へ継続。1.9のcapabilities alias一覧1行だけ既存拒否規則へ同期した。公開fixture・20 fence本文/言語ラベルは不変、runtime実行は0。

F.4〜F.5の4例は従来からillustrativeの説明例で、本文・言語・分類は保持した。前提と省略/期待規則を明示し、元4断片と正準parser構築・効果境界/FFI/Result/no_panic/deferを21静的で対照した。補助4 MIRは値完了3/診断停止1、既存result_propagationと同一入力は42。記録は`reports/spec-readability-revision/SRR-20261031-03/`。元qsort/外部FFI・実filesystem/parser/providerは実行せず、F13/F28/F30/F35/F77/F79/F100へ継続した。新しい公開fixtureは追加していない。

G/関連仕様と全章確認（SRR-20261031-04）では、chapter exact対応の9入力とnative宣言断片sec_f_1を既存frontendで静的再確認し、9受理/1 pure拒否だった。選定公開main6件の補助MIRは全件42、readyとbody/second/firstの出力も確認。全20 fenceの内容/言語/分類は不変。分類/fixture対応を、歴史的sec_*全体・for/test harness/native backend・全engineの成功に読み替えない。初回の全50見出し確認は完了したが、E05は意味判断待ちであり文書完了ではない。記録は`reports/spec-readability-revision/SRR-20261031-04/`。
