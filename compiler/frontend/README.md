# 開発用フロントエンド

入力ファイルの読込みから解析、診断の表示、成果物の出力までを結びます。公開コマンドとデバッガは [tools/reml](../../tools/reml/README.md) にあります。

## 主要モジュール

- [構文解析](../syntax/README.md) は字句、構文木、診断データ、ストリーミング入力を扱います。
- [意味解析](../analysis/README.md) は型と効果を検査し、型付き構文木を [MIR](../mir/README.md) に変換します。
- [パイプライン](src/pipeline/mod.rs) は各段階の呼び出し、[出力](src/output/cli.rs) は端末と JSON、[実行時情報](src/diagnostic/effects.rs) は能力と段階の監査を扱います。
- [整形](../../tools/fmt/README.md)と [LSP](../../tools/lsp/README.md) は単独でも使用できます。

## CLI
- `reml_frontend`: 入力ソースを解析し JSON を出力する CLI
- `remlc`: マニフェスト/設定の検証やテンプレート作成を行う CLI
- `reml_corpus_audit`: corpusの収集・解析・集計を行う開発用 CLI（[bin/reml_corpus_audit.rs](src/bin/reml_corpus_audit.rs)）

### runtime phase の適用範囲
- `reml_frontend` の `--runtime-phase` は「型検査成功後に追加診断を生成する」用途です。
- 現行実装で実行対象になるのは次の practical シナリオのみです。
  - `tests/examples/practical/std_path/security_check/relative_denied.reml`
  - `tests/examples/practical/std_system_runtime/capability/stage_mismatch_runtime_bridge.reml`
  - `tests/examples/practical/std_tools_test/snapshot/basic_ok.reml`
  - `tests/examples/practical/std_tools_test/table/basic_ok.reml`
  - `tests/examples/practical/std_tools_test/fuzz/basic_ok.reml`
- 上記以外の入力では runtime phase を有効にしても追加診断は生成されません。

## ビルド/テスト
```
cargo build --manifest-path compiler/frontend/Cargo.toml
cargo test --manifest-path compiler/frontend/Cargo.toml
```

macOSで標準リンカのassertionが発生する場合は、リポジトリのリンク指示に従いlldを指定します。doc試験のリンクには `RUSTDOCFLAGS` も指定します。profileや試験の期待値は変更しません。

```bash
RUSTFLAGS="-C link-arg=-fuse-ld=lld" RUSTDOCFLAGS="-C link-arg=-fuse-ld=lld" cargo test --manifest-path compiler/frontend/Cargo.toml --doc
```

### 統合試験の追加

`tests/` の試験ファイルは、実行ファイルの数を抑えるために `tests/groups/` の7つにまとめています。新しいファイルは、内容の近いまとまりに `#[path = "../ファイル名.rs"]` と `mod` で加えます。加え忘れは `test_groups` の試験が検出します。1つのファイルだけを実行するときは、まとまりとファイル名を指定します。

```bash
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test typeck_core typeck_error::
```

スナップショット名はファイル名に依存するので、`insta` を使う試験は `Cargo.toml` の `[[test]]` に単独で登録します。

### オプション
- `--features schema`: JSON Schema を出力するための補助を有効化

## 保守時の担当と追加先

CLI、LSP、整形は[共通の解析入口](../syntax/src/analysis.rs)を使う。通常の入力は実行設定と構文上限を保持し、CLI のストリーミング入力では継続を完了まで処理する。[LSP](../../tools/lsp/README.md) と [整形](../../tools/fmt/README.md) の入出力はそれぞれのツールが担当する。既存の Rust API を維持するために [lib.rs](src/lib.rs) から同じクレートのモジュールとして組み込む。

| 責務 | 担当 | 追加時の境界 |
| --- | --- | --- |
| 推論の入口・package/import・witnessと式推論 | [typeck/driver.rs](../analysis/src/typeck/driver.rs)・[typeck/driver/](../analysis/src/typeck/driver/) | family担当へ処理を追加し、共有推論state・診断・witnessの順序は既存の統括を通す |
| 文法の構築と再帰接続 | [parser/](../syntax/src/parser/)・[parser/mod.rs](../syntax/src/parser/mod.rs) | leaf・型・pattern・式・宣言の担当を使い、相互再帰のdeclare/defineを一つの統括で接続する |
| LSP requestの意味処理 | [lsp/server/](../../tools/lsp/src/server/) | requestの担当へ追加し、文書version・UTF-16・応答順序は既存の共有stateとprotocolを通す |
| LSP transport・protocol・session | [lsp/frame.rs](../../tools/lsp/src/frame.rs)・[lsp/protocol.rs](../../tools/lsp/src/protocol.rs)・[lsp/session.rs](../../tools/lsp/src/session.rs) | stdio/frameとrequestの意味処理を分け、handlerから別のtransportを起動しない |
| frontend CLIの引数・command・出力・I/O | [bin/reml_frontend/](src/bin/reml_frontend/) | cli_arguments/cli_entryと各command担当を使い、[bin/reml_frontend.rs](src/bin/reml_frontend.rs) は接続を保持する |
| corpus監査の収集・解析・集計・保存 | [bin/reml_corpus_audit.rs](src/bin/reml_corpus_audit.rs) | 公開corpus/schemaとsource/entry寿命を保ち、frontend CLIの引数状態を共有しない |
| auditとstreaming | [pipeline/](src/pipeline/)・[streaming/](../syntax/src/streaming/) | pipelineはaudit担当として使い、CLI全体の統括を名前だけで移さない |

`reml_frontend.rs` とprivate担当のcrate内接続を維持します。`cargo xtask structure-check` はこの入口と担当からcrate外の本体を指す `#[path]` とコードの `include!` を拒否します。通常のruntime/core依存やデータの `include_str!` は既存の契約に従います。

純粋な共有値は型identityを維持してruntime-core/text-coreの担当を直接参照します。manifest読込み、plugin、実計測、native parse/FFI等のhost操作は既存runtime連携やCLIのhost担当に残し、純粋な型の担当へ持ち込みません。parserとstd.parse engineを統合したり、推論担当で証明kernelの受理条件を変更したりしません。

### 型推論の追加先と借用状態

| 責務 | 担当 | 維持する境界 |
| --- | --- | --- |
| 式種別の推論 | [driver/expression/](../analysis/src/typeck/driver/expression/) | 種別ごとのhandlerへ追加する。式の共通計数、関連定数の先行解決、型適用の観測は `driver.rs` の `infer_expr_with_state` / `infer_expr_with_state_inner` を通す |
| Identifier / ModulePath の名前参照 | [expression/reference_state.rs](../analysis/src/typeck/driver/expression/reference_state.rs) | `NameLookupState` は環境とsolverを共有参照し、型変数生成・統計・計測・診断だけを可変借用する。制約・dictionary参照・loop状態を不要に追加しない |
| packageのtrait依存とartifact公開 | [driver/package.rs](../analysis/src/typeck/driver/package.rs) | 検査中の `PackageImports` と公開時の `PackageArtifactContext` を分ける。lockの依存解決と公開判定の順序を保つ |
| 複数source moduleの接続 | [driver/source_modules.rs](../analysis/src/typeck/driver/source_modules.rs) | 宣言・初期化・成果物の結合をこの担当へ追加し、個々の式handlerへsource探索を持ち込まない |
| 診断の構築と集約 | [driver/diagnostics/](../analysis/src/typeck/driver/diagnostics/) | code/message/span/notesはfamily担当で構築する。診断の追加順は呼出側、圧縮と派生診断の抑制は既存の集約担当を使う |
| witnessの確定 | [driver/witness/](../analysis/src/typeck/driver/witness/) | trait proofからの構築とmatch coverageの封印を既存担当へ委譲し、handlerで別の受理・封印経路を作らない |
| 推論・診断・契約の試験 | [driver/tests/](../analysis/src/typeck/driver/tests/) | inference、diagnostics、allocation、propagation、safety、invariants、registryの担当へ配置する。公開integration試験は `tests/` の既存入口を維持する |

`InferState` は環境・型変数生成・solver・制約・統計・計測・診断・dictionary参照・loop状態を借用して接続します。handlerの分離のためにこれらをコピーして独立した推論を始めず、使うfieldを限定した借用を選びます。関数本体のloop状態は関数ごとに作り、scopeの出入り、制約追加、診断、成果物の順序を呼出側と担当の間で保ちます。

[parser/mod.rs](../syntax/src/parser/mod.rs) は文法の相互再帰接続、公開入口と型、parserの生成・直接回復呼出し・段階の順序を担当します。回復・診断・正規化の処理は下表の担当へ追加し、rootへ集約し直さないでください。M05cの177責務の本体分割・状態と依存の整理・理由付き保持は [現在の責務レビュー（移行元の記録）](../../docs/migration/README.md#過去の記録を調べる) に対応しています。字句や構文の変更時は [字句解析](../syntax/src/lexer/mod.rs) と [構文木](../syntax/src/parser/ast.rs) の受け渡しを確認し、診断や回復の差を呼び出し側でも照合してください。入出力と表示は利用側が担当します。

### parserの回復・診断・正規化の追加先

| 責務 | 担当 | 維持する境界 |
| --- | --- | --- |
| 回復診断の上限とcheckpoint | [recover_control.rs](../syntax/src/parser/recover_control.rs) | controllerの単一状態を更新し、開始・入力順の記録・flow有無の終了を接続する。公開型のpathと診断の結合順を保つ |
| token解析の段別接続 | [token_driver.rs](../syntax/src/parser/token_driver.rs)・[parser/mod.rs](../syntax/src/parser/mod.rs) | parserとprefixは元root統括owner、入力はtokens/consumed、errorはowned Vec/必要借用、ASTはmutable Option/header/use/source、traceはowned prefix events/AST借用だけ。元回復通知・first legacy・正規化とfatal AST破棄・trace順を保つ |
| driverの診断初期化 | [initial_diagnostics.rs](../syntax/src/parser/initial_diagnostics.rs) | profile、字句error/warning、token検出を元順に追加する。全ParserOptionsやstreaming状態を持たせない |
| driverの診断後処理 | [final_diagnostics.rs](../syntax/src/parser/final_diagnostics.rs) | 診断Vecを所有し、compatibility、空trace補完、AST診断を接続する。既存traceを上書きしない |
| AST traceの走査 | [trace_walk.rs](../syntax/src/parser/trace_walk.rs) | events Vecは呼出し元owner、十三担当へ必要AST部分/Span/labelだけを借用する。元enter/resume→子→leaveとlabel生成・clone・move順を保つ。旧通常SIGKILLを別保存し、最新epochで通常73exact/strict/fmtと本文対応レビューを完了。領域全体の終了条件は台帳を参照する |
| traceイベントのID・構築 | [trace_events.rs](../syntax/src/parser/trace_events.rs) | 公開イベント型はrootに保持する。式・効果の共通builderへ必要kind/Span/event-kind/owned labelだけを渡し、一イベントへmoveする。追加clone無し。label公開signature、元field評価順、operation resumeのInto一回consumeを保つ |
| use/宣言の名前衝突 | [use_conflicts.rs](../syntax/src/parser/use_conflicts.rs) | bindings Vecとseen Mapは統括が所有する。宣言・パターンの各担当へ必要Ident/Pattern部分だけを借用し、clone/field順・安定sort・宣言同士skip・最初の起点・診断順を保つ |
| 旧cfg診断の走査とtarget集合 | [cfg_diagnostics.rs](../syntax/src/parser/cfg_diagnostics.rs) | 元から未呼出しの検査入口を有効化しない。RunConfigは集合構築だけ、各walkは必要AST部分・診断Vec・read-only registryを借用する。Match本体→guard、元対象外と属性/子順を保つ |
| トップレベル式とuseの方針診断 | [module_policy.rs](../syntax/src/parser/module_policy.rs) | empty guard/first spanとNestedの両検査skipを統括で保つ。構築へOption<Span>だけ、root-use検査へUseDecl sliceだけを渡し、invalid_super入力順→名前衝突と全診断field/notesを保つ |
| 結果公開と旧Replyのadapter | [result_adapter.rs](../syntax/src/parser/result_adapter.rs) | fieldのmove・公開順は統括。cfg処理はAST/config/診断、AST検査はmodule/診断、offsetはslice、旧Replyはsource/module/errorだけを渡す。AST無しでも元Environment構築、cfg→use→rec順と元clone位置を保つ |
| 期待トークン診断とParseErrorの整形 | [expected_diagnostics.rs](../syntax/src/parser/expected_diagnostics.rs) | collector・診断・context Vecは各統括が所有する。補助へ期待列/label/summaryだけを借用し、括弧優先の補足、noteのguard、context_note→humanized、要約mergeとmessage空時のmoveを保つ。内部型定義はrootに保持する |
| 期待トークン候補と式文脈の分類 | [expected_tokens.rs](../syntax/src/parser/expected_tokens.rs) | keywordを最初に判定し、literal/記号の担当へTokenKindだけを借用する。出力Vecの元構築式・候補field・固定順を保ち、設定や可変状態を持たせない。expr文脈の三flagは単一predicateに保つ |
| トークン診断とtest括弧状態 | [token_diagnostics.rs](../syntax/src/parser/token_diagnostics.rs) | emitted/pendingとowners/pending/previous_kind・診断Vecは統括が所有する。scope helperはowners/pendingだけ借用し、構築はSpan/必要keyword/char issueだけ。take→insert短絡・qualified skip・状態更新/診断順を保つ。公開Unicode bridgeはrootに保持する |
| module/use先読みとpath・suffix解析 | [prefix.rs](../syntax/src/parser/prefix.rs) | prefix型とVecはroot/統括に保持する。cursor/Span/対象tree・alias/nestedだけ借用し、staticのpath/treeはroot owner、解析したitems/item/aliasだけ戻す。元clone・置換・失敗drop・consume/events順を保つ |
| streaming標本・期待情報・packrat記録 | [stream_records.rs](../syntax/src/parser/stream_records.rs) | 標本SmallVecと期待情報は統括が所有する。採取へtokens/span/標本だけ、summaryへhumanized/message/labelsだけを渡し、既存StreamingStateを借用して検索→保存→6/2追加検索とtrace/budget計数を保つ |
| parser設定のnamespace投影 | [option_extensions.rs](../syntax/src/parser/option_extensions.rs) | 公開ParserOptionsと短いbuilderはroot、private selectorへ必要namespaceのValueだけ渡す。object→key→strの短絡とprofile/localeの既存parse/default・設定field構築順を保つ |
| driverのstream観測 | [stream_observation.rs](../syntax/src/parser/stream_observation.rs) | StreamingStateはroot統括が所有し、観測は共有参照だけを借用する。cache→trace drain→metrics→snapshotの順に四結果を返し、rootのrecovered判定/後処理/結果field順を保つ |
| 効果operationの型注釈欠落診断 | [effect_operations.rs](../syntax/src/parser/effect_operations.rs) | effects→operationsの走査とsignatureのskipは統括が保ち、診断builderへSpanだけを渡す。診断Vecは呼出し元が所有し、既存同codeがあっても元どおり検査を続ける |
| rec式の形・代入位置の診断 | [rec_lambdas.rs](../syntax/src/parser/rec_lambdas.rs) | 診断Vecは呼出し元が所有する。式・文の代入検査を共有し、必要なAST部分だけを借用する。位置の診断→対象→値、Block statements→defers、handler Operationだけの元走査順を保つ |
| handleのwith欠落診断 | [effect_handlers.rs](../syntax/src/parser/effect_handlers.rs) | 診断Vecは呼出し元owner、十一担当へ必要ASTだけを借用する。既存診断による全体抑制、自己診断→target、元対象外と診断順を維持。旧通常SIGKILLを別保存し、最新epochで通常78exact/strict/fmtと本文対応レビューを完了。領域全体の終了条件は台帳を参照する |
| extern所有権のsubject/型検査 | [extern_ownership.rs](../syntax/src/parser/extern_ownership.rs) | 引数表と重複集合は一extern宣言が所有する。最初のparameter値・result trueの探索、型解決、型診断、重複診断を分け、型拒否後も重複を記録する元順を保つ |
| ownership属性の構造constraint | [ownership_constraints.rs](../syntax/src/parser/ownership_constraints.rs) | 値map/issue Vecは統括が所有する。field投影とmode別担当へ必要なOptionだけを渡し、sinkはVecの可変借用とSpanを持つ。alias後勝ちと早期拒否・診断順を保つ |
| 属性引数schemaの検査 | [attribute_arguments.rs](../syntax/src/parser/attribute_arguments.rs) | issues Vecとnamed引数のseenを一検査で保つ。入力順の診断とschema順の必須fieldを維持し、一引数・必要な集合/Vecだけを各担当へ借用する |
| registry属性の段階検証 | [registered_attributes.rs](../syntax/src/parser/registered_attributes.rs) | 一対象の重複mapとtag集合だけを所有する。未知・未対応・内部専用の早期終了、対象・引数・tag・重複の順を保ち、各担当へ必要なfieldだけ渡す |
| 属性診断のAST走査 | [attribute_diagnostics.rs](../syntax/src/parser/attribute_diagnostics.rs) | ASTは読み取り借用、診断Vecは呼出し元が所有する。式・宣言の複合担当へ必要な部分だけ渡し、属性検証→本体と子の診断順を保つ |
| 入れ子matchの正規化 | [nested_match.rs](../syntax/src/parser/nested_match.rs) | mutable AST部分とsourceだけを借用する。childの走査順、indentationによるspill、pattern/spanを保つ |
| 文字列補間のsegment走査 | [interpolation_scanner.rs](../syntax/src/parser/interpolation_scanner.rs) | 外側はcharsとcursor、式内は深さ・出力・lexical modeを所有する。quote/comment内のbraceと追加文字消費、閉鎖・空式の診断順を保つ |
| 補間ASTの正規化 | [interpolation_normalize.rs](../syntax/src/parser/interpolation_normalize.rs) | literalのkind書換えと子ASTの走査を分け、必要なAST部分・診断Vecだけを渡す。Raw非変換、format第一引数skip、診断順と失敗時のkind非置換を保つ |
| 補間式のspan射影 | [interpolation_spans.rs](../syntax/src/parser/interpolation_spans.rs) | ASTは呼出し元owner、九担当へ必要mutable子ASTとSpan Copyだけを渡す。expr/arm/stmt/handler entryの更新順と元対象外のpattern/識別子等を保つ。旧通常SIGKILLを別保存し、最新epochで通常82exact/strict/fmtと本文対応レビューを完了。領域全体の終了条件は台帳を参照する |

正規化の担当へparser設定・flow・host操作を追加しません。token解析の統括はrootでparserの生成・直接回復呼出し・元所有期間を保ち、入力・error・AST・traceの四担当は `token_driver.rs` に接続しています。旧通常SIGKILLを別保存し、最新epochの通常88exact/strict/fmtと本文対応レビューを完了しました。領域の終了条件はCMR台帳の実結果を参照します。
