# P50 portable std.parse 第1 slice architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-13  
状態: C1 COMPLETE / C2 AUTHORIZED

8候補を8個の別実装へ増やさない。`parse_all`と`parse_prefix`だけを新しい正準runnerとし、`parser.cut` / `map` / `or` / `pure` / `recover` / `repeat`はそれぞれ既存`std.parse.cut` / `map` / `or` / `ok` / `recover` / `repeat`へのname-compatibility spellingとする。互換面は同じcanonical backend/runtime ownerへlowerし、二重のlifecycleや別の診断意味論を持たない。

runner署名は既存の結果モデルへ収束する。`parse_all<T>(Parser<T>, Str, ParseLimits) -> ParseResult<T>`はEOFを必須とし、末尾入力を通常の診断付きfailureとして返す。`parse_prefix<T>(...) -> ParseResultWithRest<T>`は未消費suffixを`rest`へ保持する。candidate draftの`Result<T, ParseError>`と`ParseResult<T>`だけでは、複数診断・recovery状態・remainderを失うため採用しない。defaultはsource sugarだけでABIではlimitsを明示する。

新しい`Recovery<T>`型は追加しない。互換`parser.recover`は既存の`recover(parser, until: Parser<()>, with: T)`へ一致させ、同期parserとfallback値を明示する。`Range<usize>`も採用せず、`repeat(parser, min: Int, max: Option<Int>)`へ一致させる。`min < 0`、`max < min`、空成功childの反復はfail closedとする。

combinator入力はcall中borrowである。ただしsuccessor parserは子parser、callback closure、fallback値をimmutable plan内へretainし、最終ownerで一度dropする。runner結果はvalue、diagnostic、span、remainderを再帰所有する既存aggregate carrierを再利用する。新runner 2面だけをversioned direct-native wrapperへ接続し、互換6面には新しいruntime symbolを作らない。

Darwin arm64では8 spellingのAOT、full/prefix、commit、callback、recovery、bounds、owner balanceを実証する。portable面なのでwasm32-wasip2でもhost capabilityなしのparse coreとして同じ署名を要求するが、C2監査では現行portable runtimeが限定的なsession providerだけで、full `Parser<T>` / result carrierを提供しないことを確認した。このため現時点のWasm実行はartifact公開前の明示的fail-closeを正本とし、限定sessionを互換実装へ数えない。JIT、interpreter、Linux、Windowsへは外挿しない。
