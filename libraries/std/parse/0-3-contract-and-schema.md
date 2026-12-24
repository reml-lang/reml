# Canonical contract and schema

更新日時: 2026-08-29 15:06 JST

状態: G8 implementation

## 1. 正本

機械可読なplan contractの正本は `libraries/std/parse/plan/data/parse_plan_contract_v1.json` である。Rust表現とverifier / evaluatorの正本は `libraries/std/parse/plan/src/lib.rs` である。公開operation identity、stability、engine availabilityの正本は既存の `libraries/std/parse/api/values/` を維持する。

この三者の役割を混ぜない。

| contract | owner | 内容 |
|---|---|---|
| stdlib surface | `reml_contracts` parse catalog | operation ID、公開名、型scheme owner、effect、availability、ABI route |
| parser plan wire | `parse_plan_contract_v1.json` | format version、field、node operation、value/callback kind、resource field、public lowering mapping |
| parser semantics | `reml_parse_plan` | graph verifier、型推論、入力走査、backtracking、cut、recovery、diagnostic merge、budget、result envelope |

## 2. `ParserPlan` v1

`ParserPlan` はowned dataであり、engine pointer、Rust closure、MIR slotを含めない。

| field | 必須 | 意味 |
|---|---|---|
| `version` | yes | wire format version。現在は1のみ |
| `root` | yes | 実行開始node ID |
| `nodes` | yes | index-stable node graph |
| `constants` | no | deduplicate可能なowned `PlanValue` pool |
| `source_map` | no | node IDからplan生成元source ID / byte spanへの写像 |
| `declared_limits` | no | caller budgetを強めるplan側上限。caller上限を緩めない |
| `metadata` | no | semanticsに影響しないstring metadata |

source mapのspanはplanを生成したReml source上のbyte offsetであり、parse対象input上の`ByteSpan`とは別である。label診断では前者を`secondary_spans`、後者を`primary_span`へ投影し、同じfieldへ混在させない。

## 3. Node、value、callback

v1 node operationは次の64種である。

`attempt`, `byte_any`, `byte_literal`, `byte_range`, `boundary`, `case_insensitive_literal`, `char_literal`, `char_set`, `chain`, `choice`, `column`, `commit`, `constant`, `context`, `cut`, `eof`, `fail`, `float`, `forbid_bidi_controls`, `grapheme`, `identifier`, `line_comment`, `block_comment`, `indent`, `integer`, `integer_auto`, `item`, `label`, `literal`, `length_prefixed`, `line_ending`, `layout`, `layout_token`, `lookahead`, `map`, `many_till`, `not_followed_by`, `optional`, `peek`, `position`, `recover_default`, `recover_block`, `repeat`, `satisfy`, `separated`, `skip_left`, `skip_right`, `string_literal`, `sync_to`, `then`, `take_bytes`, `take_codepoints`, `take_text`, `take_while`, `till`, `token_any`, `token_kind`, `token_lexeme`, `token_position`, `unicode_class`, `unsigned`, `value`, `whitespace`, `remaining_bytes`

`unknown` はwire上の正規operationではなく、将来tagをdecodeしてverifierで `parse.plan.unknown_operation` にするfail-closed carrierである。

value kindは `unit`, `bool`, `char`, `int`, `float`, `text`, `bytes`, `tuple`, `list`, `record`, `variant`, `any`。`variant` は `Some` / `None` 等のtagged valueを表す。`any` はcallback境界の未指定型だけに使い、concrete node outputでは可能な限り具体型を推論する。

callbackは次の二種である。

- `named`: engine adapterがsymbolをReml関数へ解決する。入力 / 出力 `ValueKind` をplan verifierとcallback return検査に使う。
- `opaque_closure`: identity、required capability、入力 / 出力型を持つ。capabilityなしではexecution開始前に拒否する。serialized closure本体やengine pointerをplanへ埋めない。

## 4. Resource contract

callerの `ExecutionLimits` とplanの `declared_limits` はfieldごとの最小値を実効上限とする。

| field | 対象 |
|---|---|
| `max_input_bytes` | parse対象input byte length |
| `max_steps` | evaluator safe point |
| `max_call_depth` | plan graph evaluation depth |
| `max_diagnostics` | recovery diagnostic count |
| `max_repeat_items` | repeat / separated output count |
| `max_expected_items` | farthest failureでmergeする期待項目数 |
| `max_context_depth` | context stack depth |
| `max_recovery_scan` | 一回の回復で走査するinput unit数 |

plan verifier自体にもnode、edge、depth、constant count / bytes、source mapping countの上限がある。0のdeclared limit、不正range、budget超過は実行前に拒否する。

## 5. Public lowering inventory

次はG3でproduction routeを移す対象である。表は機械可読manifestからのprojectionであり、行の欠落、重複、未知node、stdlib catalogにない公開名はtest failureになる。

| public operation | plan node | input kind | stage |
|---|---|---|---|
| `std.parse.attempt` | `attempt` | `text` | `g3_migration` |
| `std.parse.bol` | `boundary` | `text` | `production_hardening_s1` |
| `std.parse.chainl1` | `chain` | `text` | `production_hardening_s1` |
| `std.parse.chainr1` | `chain` | `text` | `production_hardening_s1` |
| `std.parse.choice` | `choice` | `text` | `g3_migration` |
| `std.parse.column` | `column` | `text` | `production_hardening_s1` |
| `std.parse.cut` | `cut` | `text` | `g3_migration` |
| `std.parse.eof` | `eof` | `text` | `g3_migration` |
| `std.parse.eol` | `boundary` | `text` | `production_hardening_s1` |
| `std.parse.fail` | `fail` | `text` | `production_hardening_s1` |
| `std.parse.fail_error` | `fail` | `text` | `production_hardening_s1` |
| `std.parse.float` | `float` | `text` | `production_hardening_s1` |
| `std.parse.forbid_bidi_controls` | `forbid_bidi_controls` | `text` | `production_hardening_s1` |
| `std.parse.grapheme` | `grapheme` | `text` | `production_hardening_s1` |
| `std.parse.int` | `integer` | `text` | `production_hardening_s1` |
| `std.parse.int10` | `integer` | `text` | `g3_migration` |
| `std.parse.int_auto` | `integer_auto` | `text` | `production_hardening_s1` |
| `std.parse.hspace0` | `whitespace` | `text` | `production_hardening_s1` |
| `std.parse.hspace1` | `whitespace` | `text` | `production_hardening_s1` |
| `std.parse.indent_eq` | `indent` | `text` | `production_hardening_s1` |
| `std.parse.indent_gt` | `indent` | `text` | `production_hardening_s1` |
| `std.parse.label` | `label` | `text` | `g3_migration` |
| `std.parse.line_ending` | `line_ending` | `text` | `production_hardening_s1` |
| `std.parse.layout` | `layout` | `text` | `production_hardening_s1` |
| `std.parse.layout_token` | `layout_token` | `text` | `production_hardening_s1` |
| `std.parse.string` | `literal` | `text` | `g3_migration` |
| `std.parse.string_lit` | `string_literal` | `text` | `production_hardening_s1` |
| `std.parse.string_multiline` | `string_literal` | `text` | `production_hardening_s1` |
| `std.parse.string_raw` | `string_literal` | `text` | `production_hardening_s1` |
| `std.parse.string_raw_hash` | `string_literal` | `text` | `production_hardening_s1` |
| `std.parse.lookahead` | `lookahead` | `text` | `g3_migration` |
| `std.parse.map` | `map` | `text` | `g3_migration` |
| `std.parse.many_till` | `many_till` | `text` | `production_hardening_s1` |
| `std.parse.not_followed_by` | `not_followed_by` | `text` | `g3_migration` |
| `std.parse.none_of` | `char_set` | `text` | `production_hardening_s1` |
| `std.parse.one_of` | `char_set` | `text` | `production_hardening_s1` |
| `std.parse.string_case_insensitive` | `case_insensitive_literal` | `text` | `production_hardening_s1` |
| `std.parse.op.op_builder.new` | `chain` | `text` | `production_hardening_s1` |
| `std.parse.op.precedence` | `chain` | `text` | `production_hardening_s1` |
| `std.parse.opt` | `optional` | `text` | `g3_migration` |
| `std.parse.peek` | `peek` | `text` | `production_hardening_s1` |
| `std.parse.position` | `position` | `text` | `g3_migration` |
| `std.parse.recover_with_default` | `recover_default` | `text` | `g3_migration` |
| `std.parse.recovery.panic_block` | `recover_block` | `text` | `production_hardening_s1` |
| `std.parse.recovery.panic_until` | `recover_default` | `text` | `production_hardening_s1` |
| `std.parse.recovery.recover_missing` | `recover_default` | `text` | `production_hardening_s1` |
| `std.parse.recovery.sync_to` | `sync_to` | `text` | `production_hardening_s1` |
| `std.parse.many` | `repeat` | `text` | `g3_migration` |
| `std.parse.repeat` | `repeat` | `text` | `g3_migration` |
| `std.parse.satisfy` | `satisfy` | `text` | `g3_migration` |
| `std.parse.sep_by` | `separated` | `text` | `g3_migration` |
| `std.parse.skip_l` | `skip_left` | `text` | `g3_migration` |
| `std.parse.skip_r` | `skip_right` | `text` | `g3_migration` |
| `std.parse.space` | `whitespace` | `text` | `production_hardening_s1` |
| `std.parse.spaces0` | `whitespace` | `text` | `production_hardening_s1` |
| `std.parse.take` | `take_text` | `text` | `production_hardening_s1` |
| `std.parse.take_codepoints` | `take_codepoints` | `text` | `production_hardening_s1` |
| `std.parse.take_while` | `take_while` | `text` | `production_hardening_s1` |
| `std.parse.take_while1` | `take_while` | `text` | `production_hardening_s1` |
| `std.parse.then` | `then` | `text` | `g3_migration` |
| `std.parse.till` | `till` | `text` | `production_hardening_s1` |
| `std.parse.trim` | `skip_left` | `text` | `production_hardening_s1` |
| `std.parse.trim_with` | `skip_left` | `text` | `production_hardening_s1` |
| `std.parse.token_any` | `token_any` | `tokens` | `g6_token_input` |
| `std.parse.token_kind` | `token_kind` | `tokens` | `g6_token_input` |
| `std.parse.token_lexeme` | `token_lexeme` | `tokens` | `g6_token_input` |
| `std.parse.token_position` | `token_position` | `tokens` | `g6_token_input` |
| `std.parse.unicode_category` | `unicode_class` | `text` | `production_hardening_s1` |
| `std.parse.unicode_property` | `unicode_class` | `text` | `production_hardening_s1` |
| `std.parse.unicode_script` | `unicode_class` | `text` | `production_hardening_s1` |
| `std.parse.vspace0` | `whitespace` | `text` | `production_hardening_s1` |
| `std.parse.char_lit` | `char_literal` | `text` | `production_hardening_s1` |
| `std.parse.ok` | `value` | `text` | `g3_migration` |

node semanticsはshared evaluatorに一度だけ実装する。MIR/native adapterはplan decode/encode、value conversion、callback invocationだけを行うため、上表へoperationを追加してもengineごとのparser意味コードを追加しない。

## 6. Verification order

1. JSON decode。未知 `op` tagは `Unknown` carrierへdecodeする。
2. format version、plan/node/constant/source-map budget。
3. root、child、constant、source-map参照範囲。
4. radix、repeat bounds、declared resource limit、callback capability。
5. 全node（rootから未到達のnodeを含む）のcycle / depth。
6. node output型、choice alternatives、recovery default、callback input型。
7. 実行開始。callback output型はadapterから戻った時点でも検査する。

verification failureは `PlanEnvelope { status: verification_failure, execution_started: false }` で返す。unknown operation、型不一致、oversized graphをdecode errorやsilent fallbackへ変換しない。

## 7. Cache、identity、互換性

cache keyはcanonical serialized `ParserPlan` bytesとformat versionから作る。opaque closureを含むplanはcapabilityとengine-local identityを必要とするためpersistent cross-process cache対象外とする。suspended streaming frameもserialization対象外である。

v1 readerは未知fieldを無視できるが、未知operation、未知version、意味を変えるfield omissionは拒否する。format versionを上げる場合は、旧readerのfail-closed fixture、旧version support期間、cache invalidation、rollback判断を同じgateで追加する。

## 8. Drift検査

`reml_parse_plan` testは次を検査する。

- manifest schema/version、field、node operationの完全一致
- public loweringの重複、未知node、stage値
- lowering public pathが `reml_contracts` parse surface 183件に存在すること
- この文書のpublic lowering表にmanifest全行が存在すること
- 故意にnode欠落、duplicate lowering、unknown nodeを作ったfixtureが失敗すること
- unknown wire operation、type mismatch、constant/source-map/resource violationがexecution前に失敗すること

G3でfrontend lowering projectionとnative production providerを接続した時点で、`stage` をproduction availabilityへ更新し、owner symbolの存在検査を追加する。

## 9. Structured diagnostic envelope v2

実行結果schemaは`reml.std-parse-plan-result/2`である。各診断は`code`、任意のstable `message`、`severity`、`cause`、`unexpected`、順序を正規化した`expected`、`context`、`primary_span`、`secondary_spans`、`action`、`stage`、`notes`、任意のmachine-readable `extensions`、`fix`を持つ。severityは`error | warning | info`、causeは`lexical | syntactic | resource | contract | callback`である。`message`と`extensions`は省略時defaultを持つ後方互換fieldであり、数値変換など公開`ParseError`の意味情報をplan境界で失わないために使う。

choiceは最遠offsetだけを採用し、同一offsetでは期待集合を辞書順にmergeして`max_expected_items`で打ち切る。labelは期待集合を置換し、grammar source mapをsecondary spanに付ける。contextは外側から内側の順で保持して`max_context_depth`で打ち切る。lexer診断、text parser診断、token parser診断は同じenvelopeとrendererを使う。

回復actionは`default | insert | delete | skip`で、insert/deleteはmachine-applicable fixを持つ。strategyは`skip_until`、`insert`、`delete`、nested delimiter-aware scanである。成功する回復は入力を進めるか明示的insertを行い、`max_recovery_scan`と`max_diagnostics`を超えた場合はresource診断で停止する。

human rendererはこの構造からのみ生成する。表示文言はschema versionに含めず、JSON field/tagの破壊的変更だけがresult schemaのmajor更新を必要とする。MIRの`ParseResult.diagnostics`は全件をrecord配列へ投影する。native互換resultは先頭error handleを維持しつつ全件をsidecarへ保持し、v2の`diagnostic_count`へ実数を返す。

## 10. Immutable green tree v1

機械契約の正本は`libraries/std/parse/plan/data/green_tree_contract_v1.json`、Rust意味論の正本は`reml_parse_plan::green`である。format version 1はnode/token、source/synthetic text、trivia/synthetic/error flag、予約kind、resource limit、handle failure、source retention、thread safety、incremental availabilityを固定する。

sourceは`Arc<str>`でtreeが所有し、source tokenはUTF-8 byte spanだけを持つ。synthetic tokenだけがowned textを持つ。green node/tokenはimmutableで、node identityはcanonical content hash、named kindはnamespace/name hashである。pointer、arena slot、process-local sequenceをidentityへ入れない。

builder inputはstart/token/finish eventであり、AST semantic valueを受け取らない。不正span、unbalanced event、multiple root、node/depth/synthetic limitは`parse.green.*`でfail-closedする。arena handleはruntime/slot/generationを持ち、stale、double dispose、cross-runtimeを拒否する。

incremental modeは`full_reparse_only`である。stable identityは同じtree contentの決定性を表すが、編集後のsubtree reuseを保証しない。red facadeとincremental reparseは独立benchmark/differentialが合格するまで公開しない。

## 11. Declarative `LexerSpec` v1

### 11.1 正本と公開境界

機械可読な lexer contract の正本は `libraries/std/parse/plan/data/lexer_contract_v1.json`、Rust 表現と verifier の正本は `libraries/std/parse/plan/src/lexer.rs`、compiled matcher の正本は `libraries/std/parse/plan/src/lexer_engine.rs` である。G5 では `LexerSpec` / `LexerOutput` をopaque valueとして公開し、JSON wireからのdecode、tokenize、semantic/lossless JSON射影をMIRとnative AOTへ接続した。Reml上のtyped builderとtoken parser接続はG6で追加する。

`LexerSpec` は version、initial mode、mode 集合、rule 列、resource limit、意味に影響しない metadata からなる owned data である。rule は一意な rule name、token kind、pattern、priority、channel、active mode、mode action を持つ。同じ token kind を複数 rule から生成してよい。rule 配列順は tie-break に使わない。

### 11.2 Pattern と選択規則

v1 pattern は `empty`、`literal`、`any_char`、Unicode scalar range の `char_class`、`unicode_property`、`sequence`、`choice`、bounded/unbounded `repeat` を持つ。Unicode property の軸は `general_category`、`script`、`binary` に限定し、`regex-syntax 0.8.8` の Unicode 16.0.0 tableをcompile時scalar rangeへ展開する。手書きの部分script範囲や `Nd` / Numberの近似は使わない。未知 pattern tag、未知property軸/valueはsilent fallbackせずstructured diagnosticにする。

各入力位置と現在 mode について、選択は次の順で行う。

1. active rule が消費できる最長の lexeme を選ぶ。
2. 同じ長さなら大きい priority を選ぶ。
3. 長さと priority が同じ複数 rule は、宣言順で決めず ambiguity として拒否する。

完全に同じ pattern、または単一 scalar pattern の包含・交差は実行前に ambiguous / unreachable として検出する。一般の pattern 交差を verifier が安全に証明できない場合も、G5 の matcher compile 時または corpus 検証時に同じ stable diagnostic へ閉じる。到達不能を黙って許容して rule 順へ依存させない。

空文字へ成功する rule は `parse.lexer.zero_width_rule`、空文字へ成功する子の非ゼロ repeat は `parse.lexer.zero_width_loop` で実行前に拒否する。これにより tokenizer cursor は成功ごとに必ず前進する。

### 11.3 Channel、mode、nested token

channel の意味は次で固定する。

| channel | semantic stream | lossless stream | 用途 |
|---|---|---|---|
| `main` | 保持 | 保持 | parser が通常消費する token |
| `trivia` | 既定では除外 | 保持 | 空白、comment、formatter 用 trivia |
| `hidden` | 除外 | 除外 | 明示的に破棄する区間 |
| `named(name)` | opt-in で保持 | 保持 | doc comment など独立した副 channel |

lossless を名乗る経路で trivia を破棄してはならない。`hidden` は仕様作成者が明示的に不可逆破棄を選ぶ channel であり、tooling 用 grammar は原則 `trivia` を使う。

mode action は `stay`、`push(mode)`、`pop`、`replace(mode)` である。initial mode は stack の底であり、空 stack への pop は `parse.lexer.mode_stack_underflow`、上限超過は `parse.lexer.mode_stack_overflow` になる。push で同じ comment mode へ再入し、終了 delimiter で pop する rule により nested comment を表現する。template、string interpolation も同じ機構を使い、到達不能 mode と未知 target は実行前に拒否する。

### 11.4 Token、位置、resource limit

`LexToken` は token kind、`LexemeSpan`、`SourceSpan`、channel、token 開始時の mode を持つ。lexeme span は入力 UTF-8 bytes 上の 0-origin half-open range である。source position は 0-origin byte offset、1-origin line、1-origin Unicode scalar column とし、CRLF は一つの改行として数える。byte offset と column を混同せず、text lexer は invalid UTF-8 を受理しない。

既定 limit は mode depth 64、単一 token 16 MiB、rule 4096 件、compiled pattern state合計65,536件である。caller はこれを狭められる。0、rule/state上限超過、token上限超過を無制限として扱わない。invalid character、unterminated token、invalid UTF-8、mode stack、oversized token は manifest に固定した `parse.lexer.*` codeと入力spanで報告する。

### 11.5 G4 drift と完了境界

`reml_parse_plan` test は manifest の version、selection、channel、mode action、pattern kind、position rule、diagnostic code が Rust 表現から drift していないことを検査する。また template/nested mode、同優先度 overlap、到達不能 rule/mode、zero-width loop、invalid scalar range、未知 future pattern の fixture を deterministic に検証する。

G4 の完了は specification validation の完了である。token 列、lossless stream、line index、unterminated token の入力上 span、MIR/native 公開 API、linear-time 性能は G5 の完了条件として残る。

### 11.6 G5 公開実行境界

G5で追加した最小公開面は次である。

- `std.parse.lexer_spec.decode : Str -> Result<LexerSpec, Str>`
- `std.parse.tokenize : LexerSpec -> Str -> Str -> LexerOutput`
- `std.parse.lexer_output.to_json : LexerOutput -> Bool -> Str`

`tokenize` の第2・第3引数はsource idとsource textである。`to_json` のBoolは`false`がsemantic、`true`がlossless射影を表す。両射影は同じtokenization結果から作り、再tokenizeしない。JSON decode/to_jsonはG6のtyped builder/token inputを導入するまでのversioned bootstrap境界であり、opaque carrierのnative ownershipはruntimeのrefcount済み文字列に委ねる。compiled lexer cacheはcanonical JSONをkeyとする最大256件の共有cacheで、上限到達後は正しさを変えず再compileする。

### 11.7 G6 generic input / token cursor

canonical evaluatorの入力は`text`、`bytes`、`tokens`の明示的`InputKind`で検証する。G6の実行cursorはtext byte offsetまたはsemantic token indexをcheckpointとし、token cursorのposition、成功span、diagnostic offsetは常に保持した原sourceのUTF-8 byte offsetへ射影する。別のtoken evaluatorや再tokenize経路は持たない。

G6の公開面は次である。

- `std.parse.token_any : Parser<Str>`
- `std.parse.token_kind : Int -> Parser<Str>`
- `std.parse.token_lexeme : Str -> Parser<Str>`
- `std.parse.token_position : Parser<Span>`
- `std.parse.run_tokens : Parser<a> -> LexerOutput -> RunConfig -> ParseResult<a>`

token primitiveの値は原source上のlexemeである。`token_position`は現在tokenのsource spanを消費せず返す。text-only nodeをtoken入力へ、token-only nodeをtext/bytes入力へ渡したplanは`parse.plan.input_kind_mismatch`としてexecution開始前に拒否する。bytes kindのprimitiveと実行cursorは本書§13のbounded binary契約に従う。

## 12. Streaming lifecycle v1

機械契約の正本は`libraries/std/parse/plan/data/stream_contract_v1.json`、意味論の正本は`reml_parse_plan::stream`である。stateは`open | finished | cancelled | failed`、outcomeは`need_more | complete | cancelled | failed`で、terminal stateの再利用を拒否する。chunkはfeed時にsessionへcopyし、UTF-8はfinish時に検証する。

公開面は`config`、`feeder`、`run_stream`、`continuation`、`resume`、`finish`、`cancel`、`status`、`to_result`である。MIRとnative runtimeはsession IDをopaque continuationへ投影するが、parser node semantics、diagnostic merge、callback、resource executionは共有plan evaluatorだけが所有する。batch `execute` もborrowed complete inputを同じfinish transitionへ通す。

既定retained inputは8 MiB、hard maximumは64 MiB、既定chunkは64 KiBである。backtrack/token windowはretained以下、diagnostic上限は正数とし、違反は実行前に拒否する。window超過、invalid UTF-8、stale continuationはsilent retryやbatch fallbackを行わずterminal failureにする。cancelは1 stepでbufferを解放し、global session mapからremoveするためcancel raceの勝者は一つだけである。

v1はfinishまで入力をbounded bufferへ保持する。prefix discard、early success、64 MiB超のstreamは公開しない。この上限内では任意byte split、one-byte、empty feedがbatch resultと一致する。text は `feeder` / `resume`、bytes は `feeder_bytes` / `resume_bytes` で入力 capability を固定する。

## 13. Binary cursor / bounded substream v1

binary node は `byte_any`、`byte_literal`、`byte_range`、`take_bytes`、`unsigned`、`remaining_bytes`、`length_prefixed` である。`unsigned` は width 1 / 2 / 4 と big / little endian を検証し、concrete output は `int` とする。`take_bytes` は `bytes`、`remaining_bytes` は bounded cursor limit までの残量を `int` で返す。

length prefix は width 1 / 2、endianness、正数の `max_length`、child node を持つ。prefix値、開始offset、終了offsetはchecked arithmeticで計算し、入力全体ではなく算出したsubstream endを一時cursor limitにする。childがそのendを完全消費しなければ `parse.binary.substream_remaining`、field上限超過は `parse.binary.length_limit_exceeded`、入力不足は `parse.binary.incomplete` で失敗する。

batch `execute_bytes` は complete byte session の `finish` transitionを通り、streaming byte sessionと同一evaluatorを使う。MIR interpreterとnative runtimeも同じ`ParserPlan`を所有し、独自binary parserへfallbackしない。公開 API は `std.parse.bytes.*`、`std.parse.run_bytes`、`std.parse.stream.feeder_bytes`、`std.parse.stream.resume_bytes` である。
