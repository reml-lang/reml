# libraries/std/tools の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N135 構造比較アサーションの移行

2026-12-03 JST 採用。通常の等値検査には N145 で決めた `std.testing.assert_equal` を使う。旧 `std.tools.test.assert_eq` からの自動修正は、選ばれた `Eq` が旧構造比較と同じ合否を返し、戻り値の型の変更後も呼び出し側が使う失敗情報を保てると確認した箇所に限る。`Eq + Debug` の型条件を満たすことと、比較・失敗処理の意味が同等であることをそれぞれ確認する。 [旧 API の契約](../reference.md#511-assert_eq-compatibility境界) N145の等値検査 [MSTest の移行ルール](https://learn.microsoft.com/en-us/dotnet/core/testing/unit-testing-mstest-analyzers/mstest0068) [Rust の修正候補の適用区分](https://doc.rust-lang.org/stable/nightly-rustc/rustc_errors/enum.Applicability.html)

比較規則や失敗処理の同等性を確認できない箇所では、理由と手動の書き換え例を案内する。例えば `User` の `Eq` が ID だけを比較し、テストで表示名も確認したい場合は、ID と表示名をそれぞれ検査する。初回リリースに向けて既存の呼び出しを調査し、構造全体を比較する用途が残る場合は、比較方法が名前から分かる専用 API を検討する。 [Node.js の `deepStrictEqual`](https://nodejs.org/api/assert.html#assertdeepstrictequalactual-expected-message)

旧 `assert_eq` は移行先が揃うまで互換用に保持する。対応する公開の実行経路で代替 API と移行結果を確認し、利用状況と移行期間を踏まえて互換公開の終了を明示的に決める。反映時には、合否と失敗情報が同等な呼び出し、独自の `Eq` で合否が変わるレコード、`Eq` または `Debug` がない型、`Diagnostic` の情報を処理する呼び出し元を対照し、自動修正と手動案内の条件を確認する。 [現行の互換終了条件](../reference.md#511-assert_eq-compatibility境界) F516の実行台帳

## N137 パーサーの期待条件の構築と参照ファイルの検証

2026-12-03 JST 採用。引数だけで判定できる誤りは期待条件の構築時に `Result` で返す。`at.offset` は負の位置、`expectation.ast_span` は負の始点・終点と始点が終点より後の範囲、`expectation.metrics` は負の最小回復回数を拒否する。これらの制約がない作成関数は値を直接返す。既存の呼び出しは前置の `try` による伝搬や明示的なエラー処理へ移す。 [現行の期待条件](../reference.md#52-parser-expectation) D12の前置 `try` [Rust の `Regex::new`](https://docs.rs/regex/latest/regex/struct.Regex.html#method.new)

パーサーの実際の出力と期待条件の不一致や、スナップショット・Golden の参照ファイルに関する失敗は、テスト実行時に報告する。参照ファイルの欠落、読取り失敗、内容の不一致は診断で区別する。通常実行は検証専用とし、スナップショットの更新候補は CI 外の明示操作で生成し、レビュー後に反映する。Golden は指定された参照ルート配下の既存ファイルを読む。 [現行の検証と更新の方針](../reference.md#53-snapshotとgoldencase) [Jest のスナップショットテスト](https://jestjs.io/docs/snapshot-testing) [Insta のレビュー手順](https://insta.rs/docs/quickstart/#reviewing-snapshots)

反映時には、負の位置、負の始点・終点、逆転した範囲、負の回復回数が構築の呼び出しで失敗し、有効な期待条件を渡した場合に解析結果の不一致がテスト実行時に報告されることを公開 MIR・LLVM AOT で確認する。スナップショットと Golden の欠落・読取り失敗・不一致を対照し、通常実行で参照ファイルが生成・更新されないことも確認する。 C90 の修正・実測 F519・F520の実行台帳

## N138 診断の構築と取得をLSP通知へつなぐ

2026-12-04 JST 採用。`std.tools.lsp.diagnostic` は、範囲・重要度・メッセージから単一の `LspDiagnostic` を構築する標準 API として維持する。`official.parse.tooling.diagnostics` は、公式パーサーパッケージの `ToolingParse<T>` から `List<Diagnostic>` を取得する正式な入口とする。両者の公開契約と API ID を個別に維持し、仕様上の関係を互換転送から明示的な変換による連携へ改める。 [現行の製品境界](../reference.md#61-officialparsetoolingdiagnostics-への製品境界) [公式パーサーの公開署名](../../parse/reference.md#182-公開型と署名) [Roslyn の診断取得](https://learn.microsoft.com/en-us/dotnet/api/microsoft.codeanalysis.syntaxtree.getdiagnostics?view=roslyn-dotnet-5.0.0) [Roslyn の独自診断](https://learn.microsoft.com/en-us/visualstudio/extensibility/roslyn-analyzers-and-code-aware-library-for-immutablearrays?view=visualstudio)

パーサー由来の診断を LSP 用に変換するときは、解析に使った版のソースを参照する。元のバイト範囲から合意済みの位置符号化で範囲を求め、重要度・メッセージ・診断コード・関連情報を対応する LSP フィールドへ移す。同じサーバーから送る同一文書・同一版の構文エラーや独自の警告を一つの一覧にまとめて通知する。全件が解消した場合は空の一覧を送って前回の表示を消す。 N59の診断座標 [既存のLSP診断通知](../reference.md#6-stdtoolslsp) [LSP の診断通知](https://github.com/microsoft/language-server-protocol/blob/gh-pages/_specifications/lsp/3.17/language/publishDiagnostics.md)

反映時には、公式パーサーパッケージなしで独自の警告を構築できることと、公式パーサーの解析結果から構文診断を取得できることを公開経路で対照する。絵文字を含む同一版の文書で両方の診断を一緒に通知し、範囲、重要度、診断コード、関連情報を確認する。構文エラーだけを修正した版では警告が残り、全件を修正した版では空の一覧が通知されることも確認する。 [解析結果の版](../../parse/reference.md#183-snapshotとincremental-edit) F343の実行台帳
