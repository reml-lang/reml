//! Static declarations for CLI help. The entry point detects help in the arguments and controls exit order.

/// Prints the CLI help message.
pub(super) fn print_help(program_name: &str) {
    println!(
        "\
{prog} は Reml Rust フロントエンドです。

使用方法:
  {prog} [OPTIONS] <input.reml>
  {prog} --lsp --stdio [OPTIONS]
  {prog} semantic-query --function <NAME|DefId> [--capability <ID|ID@STAGE>] [--trait-lock <PATH> --trait-artifact <PATH>...] <input.reml>

主なオプション:
  --lsp                          Language Server モードで起動（--stdio 必須）
  --stdio                        LSP JSON-RPC を標準入出力で送受信（--lsp 必須）
  --emit-ast <PATH>              解析結果 AST を JSON で保存
  --emit-typed-ast <PATH>        型付き AST を JSON で保存
  --emit-mir <PATH>              Match/Pattern MIR を JSON で保存（--debug-mir も利用可能）
  --comptime-cache-dir <PATH>    コンパイル時評価の確定値を保存・再利用
  --incremental-cache-dir <PATH> モジュールの検査結果の保存先（既定は REML_CACHE_DIR か ~/.reml/cache の中）
  --test-harness <IDENTIFIER>    test profileのhidden harnessをmain入口として出力
  --source-label <NAME>          batch実行の診断・MIR用表示source名を上書き
  --fail-on-warning              警告を失敗として扱い、MIR の公開を停止
  --build-profile <PROFILE>      dev|test|release|production のlint profileを指定
  --emit-constraints <PATH>      Typecheck 制約を JSON で保存
  --emit-typeck-debug <PATH>     型推論デバッグ情報を JSON で保存
  --trait-lock <PATH>            package resolution lock を読み込み、依存 trait を検証
  --trait-artifact <PATH>        検証対象の依存 trait artifact（複数指定可）
  --trait-code-artifact <PATH>   environmentへ結合済みの依存 trait code artifact（複数指定可）
  --emit-trait-artifact <PATH>   公開可能な trait environment artifact を保存
  --emit-trait-code-artifact <PATH> namespace済みの実行可能 trait MIR artifact を保存
  --package-identity <PATH>      artifact 発行元の package identity JSON
  --config-format <json|toml>    設定ファイルの形式を選ぶ
  --config-compat <PROFILE>      設定ファイルの互換プロファイルを選ぶ
  --config-override <KEY=VALUE>  互換設定の項目を上書きする
  --manifest <PATH>              reml.toml マニフェストを読み込み RunConfig に反映
  --emit-effects-metrics <PATH>  効果メトリクスを JSON で保存
  --emit-lsp-config <PATH>       LSP 設定を正規化 JSON で保存
  --parse-driver                 パース専用ドライバで入力ファイルを評価し、診断を JSON 出力（型検査/Runtime をスキップ）
  --parse-driver-label <NAME>    上記ドライバで付与するラベル名（既定: expression）
  --parse-driver-profile-output <PATH> parse-driver の profile 出力先（JSON）
  --parse-driver-left-recursion <MODE> parse-driver の左再帰モード（off/on/auto）
  --parse-driver-packrat <MODE>  parse-driver の Packrat を on/off で切替
  --parse-driver-left-recursion-parser parse-driver で左再帰ガード検証用の専用パーサを使用
  --emit-diagnostics             標準出力へ診断 JSON を出力
  --syntax-recovery <MODE>       Remlソースの構文回復を collect（既定）または fail-fast に切替
  --syntax-max-diagnostics <N>   Remlソースごとに保持する構文診断の上限
  --syntax-max-recoveries <N>     Remlソースごとに適用できる構文回復の上限
  --emit-audit-log               Audit メタデータを出力（--emit-audit も利用可能）
  --emit-telemetry <KIND>[=PATH] 制約グラフ等のテレメトリを JSON で保存
  --emit-tokens <PATH>           字句解析結果を JSON で保存
  --trace-output <PATH>          Parser TraceEvent を Markdown で保存
  --lex-profile ascii|unicode    識別子プロファイルの切替
  --lex-locale <Bcp47>          識別子正規化で使用するロケール ID
  --runtime-phase on|off         パース/型検査後の runtime 診断実行フェーズを有効/無効化（既定: on）
  --no-runtime-phase             上記のショートカット（off）
  --packrat / --no-packrat       Packrat キャッシュを有効/無効化
  --allow-top-level-expr         トップレベル式を許可（サンプル検証モード）
  --no-allow-top-level-expr      トップレベル式を拒否（既定）
  --streaming / --no-streaming   Streaming Runner の有無を切替
  --effect-stage <STAGE>         Stage 要件を指定
  --ack-experimental-diagnostics 実験的 Stage の診断を Error として扱う
  --dualwrite-run-label <NAME>   dual-write ラベル設定（case も必須）
  --config <PATH>                追加設定ファイルを適用

runtime phase が実行される対象は、現行では次の practical シナリオに限定されます:
  - tests/examples/practical/std_path/security_check/relative_denied.reml
  - tests/examples/practical/std_system_runtime/capability/stage_mismatch_regression.reml
  - tests/examples/practical/std_tools_test/{{snapshot,table,fuzz}}/basic_ok.reml

これら以外にも recover, runtime capability, streaming flow などの
細かなオプションがあります。詳細は `compiler/frontend/README.md`、
`docs/guides/tooling/diagnostic-format.md`
を参照してください。

利用例:
  {prog} --output json spec/source/cases/core/literals/bnf-literal-string-raw-multiline.reml
  {prog} --lsp --stdio
",
        prog = program_name
    );
}
