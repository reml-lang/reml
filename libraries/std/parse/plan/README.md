# std.parse の実行計画と評価器

`std.parse`のengine非依存なversioned parser planと実行器です。入力走査、backtracking、commit、recovery、diagnostic merge、resource budgetの正準ownerであり、Reml callbackはhost interfaceへ委譲します。

contract dataは`data/`、回帰入力とunit testは各`src/` moduleおよび[共通の試験入力](../tests/)、公開moduleは`src/lib.rs`を入口に確認してください。非再帰plan v1は`parse_plan_contract_v1.json`、直接・相互再帰を有限rule tableで表すenvelope v1は`parse_rule_plan_contract_v1.json`が正本です。再帰planを旧readerへ暗黙fallbackしません。Reml自身のlexer/parserは`compiler/frontend`がownerです。仕様入口は[`libraries/std/parse/reference.md`](../reference.md)です。

```bash
cargo test --manifest-path libraries/std/parse/plan/Cargo.toml
cargo clippy --manifest-path libraries/std/parse/plan/Cargo.toml --all-targets -- -D warnings
```


保守変更の担当は、`src/model.rs` がplan/node/valueと検証・実行上限の保存形式、`src/contract.rs` が保存契約の読込みとdrift拒否、`src/composition.rs` が所有planの合成とID再配置、`src/verification.rs` と `src/node_validation.rs` が受理前検査、`src/output_types.rs` が出力型検査、`src/input_validation.rs` が入力種別の照合です。crate rootの公開pathを再公開で維持し、新しいnodeの保存fieldはmodel、parameterの拒否はnode validationへ追加します。合成はchild planを一回消費し、callbackの実行やhost状態を持ちません。

`src/rule_verification.rs` はrule表とzero-consumption cycleの拒否、`src/rule_analysis.rs` はnullable/FIRSTの固定点と解析report、`src/canonical.rs` は保存bytes/hashとcache寿命、`src/diagnostics.rs` は診断の保存・lexer射影・human表示、`src/execution_model.rs` は実行/観測の保存記録、`src/callback.rs` はhost契約、`src/text_support.rs` はtext補助を担当します。解析はnode sliceと専用Map/Set、診断表示は必要fieldだけを借用し、hostや評価器の可変状態を共有modelへ持ち込みません。

M06aはconsumer・release・資源の領域検証まで完了しました。評価器の担当は次のとおりです。

| private担当 | 責務と状態の境界 |
| --- | --- |
| `src/literal_scan.rs` | 文字列・文字・数値のpure走査と復号。入力だけを借用する。 |
| `src/execution_input.rs` | text/bytes/tokenの借用、座標・cursor・位置recordの射影。 |
| `src/reply.rs` | 結果の所有、prefix/suffixの診断・フラグ継承。 |
| `src/rule_calls.rs` | RuleRefの解決・観測・callback適用。step/depth/rollbackは共通入口が保持する。 |
| `src/text_terminals.rs` | 直接一致・入れ子delimiterの走査と論理深さのbudget照合。 |
| `src/scalar_terminals.rs` | 数値・文字列・文字のnodeとlexical失敗の射影。 |
| `src/character_nodes.rs` | 文字消費・集合照合・predicate・callback文字走査。走査状態とcallback結果判定を分離する。 |
| `src/token_nodes.rs` | token選択・view・位置・decode。保存値の射影はhostや評価状態を借用しない。 |
| `src/text_cursor.rs` | text境界・空白・固定長sliceと入力だけを借りる走査。 |
| `src/unicode_nodes.rs` | grapheme・Unicode範囲・bidi制御文字の照合。 |
| `src/scan_control.rs` | 終端・同期のcursor走査と成功の射影。子評価は共通入口へ委譲する。 |
| `src/choice.rs` | Choiceの子評価・backtrack計数と、最遠失敗/診断のpure merge。 |
| `src/repetition.rs` | Repeatの固定literal/一般反復、進捗状態と成功値/診断の所有。step・予算・traceの共通入口を維持。 |
| `src/terminated_repetition.rs` | ManyTillの終端先行評価、値buffer/cursorの所有とpure成功保存。 |
| `src/operator_chain.rs` | Chainの演算子列の走査、左右結合のcallback適用とbuffer所有/解放順。 |
| `src/separated_repetition.rs` | Separatedの先頭判定/区切り付き収集/最小件数、末尾許可と値buffer所有。 |
| `src/recovery_actions.rs` | Insert/Delete/Skip回復のpure span/診断/修正案/保存値。戦略・予算・回復計数はEvaluator担当に保持。 |
| `src/recovery_control.rs` | RecoverDefaultの戦略/診断予算、同期走査の進捗とliteral/Delimiterの担当。Warning/context準備はpure。 |
| `src/recovery_block.rs` | RecoverBlockの子/開閉parser走査、cursor差分の進捗と診断/保存値。Warning/context pure準備だけを共有。 |
| `src/callback_maps.rs` | Mapのchild値/Reply所有とcallback計数/呼出し、read-only結果判定、pure callback診断。 |
| `src/diagnostic_nodes.rs` | Label/Contextの子評価・観測、pure source span/context編集。 |
| `src/evaluator_diagnostics.rs` | 入力診断の座標/表示射影、resource診断置換、pure callback error診断。 |
| `src/evaluator_limits.rs` | cursor窓/step-depthのpure上限判定とEvaluatorの計数更新。 |
| `src/evaluator_control.rs` | 唯一Evaluator状態ownerとlayoutの正常失敗時rollback境界。 |
| `src/evaluator_dispatch.rs` | step/index/trace前処理と76nodeの宣言的対応表。意味処理と回復gateは各ownerへ。 |
| `src/observation_collector.rs` | 観測状態の唯一owner、local trace/timing更新と既存TLS接続。 |
| `src/retained_allocations.rs` | 推定値/共有Text identityの唯一owner、値familyと診断の従来allocation計上。 |
| `src/observed_execution.rs` | opt-in観測のcanonical metadata準備、TLS/time実行、保存結果構築と公開Text/Bytes入口。 |
| `src/basic_execution.rs` | 公開complete/token/rule入口、検証後の予算・評価開始、entry callback、結果構築。 |
| `src/backtracking.rs` | backtracking/先読み/commitのlayout保存・復元/計数、Replyだけのpure値加工。 |
| `src/sequences.rs` | Then/Skipの子評価順と値投影・prefix診断/flagsのmove。短い個別leafで異なる条件を維持。 |
| `src/binary_window.rs` | 長さ付きsubstreamのpure境界計算、cursor上限の借用・復元、子結果の判定。 |
| `src/binary_crc.rs` | CRCのpayload境界・診断・返値とpayloadだけのpure checksum。 |
| `src/binary_varint.rs` | varint走査・zigzag・返値。pure走査はcode/offsetだけを返し、診断は評価器で構築する。 |
| `src/binary_bits.rs` | bit field・pattern・padding。cursorと値構築は入力slice/field幅/bit順だけを借りる。 |
| `src/binary_integer.rs` | 整数の入力境界、endian復号、符号拡張、wide保存値。復号・保存値は入力/整数だけを受け取る。 |
| `src/binary_terminals.rs` | byte照合・固定長slice・magicとbinary診断。診断整形は評価状態を借用しない。 |
| `src/layout.rs` | profile/stack/pending/cursorの所有、字下げ走査・遷移・診断。失敗時の状態復元は共通評価入口が保持する。 |

M06bは巨大な評価関数・状態・依存の整理に加え、全node/共有担当、保存model、変更前後のnormal/release・consumer・資源検証、終了レビューまで完了しました。runtime combinatorのM06cも領域終了レビューを完了しています。当時の記録は保守性改善の台帳を参照してください。modelやcontractからruntime/frontend/engine固有表現への依存を追加しません。

`cargo xtask structure-check` は、parse-planからruntime/FFI/frontend/backend/interpreter/executionへの通常・build依存を拒否します。host callbackは既存interfaceを介して接続し、dev依存の契約fixtureと本体の依存方向を区別してください。

同検査は `src/` の内部 `#[path]` とデータの `include_str!` を許可し、crate外の実装本体を指す `#[path]` とコードの `include!` を拒否します。公開入口・model・validator・評価dispatch/状態・callbackの担当pathも確認し、engineのsourceを直接取り込んで境界を迂回しないようにします。
