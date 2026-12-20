# 用語集

言語仕様書と参照資料に出てくる用語を、使われる場面ごとに調べられます。構文、型、提供条件の詳細は、各項目の参照先で確認してください。

- [値・型・効果](#値型効果)
- [ソースと Unicode](#ソースと-unicode)
- [パーサー実行モデル](#パーサー実行モデル)
- [実行環境と並行処理](#実行環境と並行処理)
- [標準ライブラリの利用](#標準ライブラリの利用)
- [診断と監査](#診断と監査)
- [DSL・拡張・開発ツール](#dsl拡張開発ツール)
- [監査・移行関連](#監査移行関連)

<a name="言語コアと型システム"></a>
<a name="データモデルと型安全性"></a>

## 値・型・効果

### 型の構造と同一性

- **代数的データ型 (ADT)** — 複数のバリアントを選択肢として持つ型。各バリアントはコンストラクタで生成し、パターンマッチで区別する。[A.2](../../../spec/values/values-and-types.md#a2-合成型データ構造の表現)を参照。
- **型エイリアス (Type Alias)** — `type alias Name = T` で既存の型 `T` に別名を付ける定義。元の型と同一の型として扱い、別の型としての区別は導入しない。[A.4](../../../spec/values/values-and-types.md#a4-型エイリアス別名とニュータイプ)を参照。
- **ニュータイプ (Newtype)** — `type Name = new T` で、元の型 `T` と区別される新しい型を定義する仕組み。元の型と同じ表現・ABIを使うが、暗黙変換は行わない。値はコンストラクタで明示的に包む。[A.4](../../../spec/values/values-and-types.md#a4-型エイリアス別名とニュータイプ)を参照。
- **構造的型システム (Structural Type System)** — 構成要素の型やfield等の構造に基づいて型を対応付ける方式。Remlの構造レコードと、展開した型aliasの単一化で使う。newtype等の名前で区別する型（nominalな型）やtrait実装を、構造の一致だけで同一視しない。[A.2](../../../spec/values/values-and-types.md#a2-合成型データ構造の表現)、[A.4](../../../spec/values/values-and-types.md#a4-型エイリアス別名とニュータイプ)、[B](../../../spec/values/traits.md#b-トレイトtrait-型の振る舞いと制約)を参照。
- **パターン網羅性 (Pattern Exhaustiveness)** — 対象型が取り得る値を、matchのいずれかのarmで処理できるか調べる検査。未処理の値が残ると `pattern.exhaustiveness.missing` のError、先行armがすべてを覆って後続armへ到達できない場合はWarningとなる。whenガード付きarmは網羅性へ寄与しない。[網羅性の保証](../../../spec/values/patterns.md#d2-網羅性exhaustivenessの保証)を参照。
- **トレイト (Trait)** — 型が提供する操作と、その制約をまとめる仕組み。`Add` などのトレイトと `impl` によって、演算子や汎用 API が使う実装を静的に解決する。[B](../../../spec/values/traits.md#b-トレイトtrait-型の振る舞いと制約)を参照。
- **コヒーレンスと孤児規則** — コヒーレンスは、対象の型とトレイトから使う実装を一意に決めるための一貫性の規則。孤児規則は `impl` を追加できる定義元を制限し、重複禁止は実装の競合を防ぐ。モジュールの定義元、package の所有関係、alias・newtype の扱いは[B.2](../../../spec/values/traits.md#b2-実装の競合を防ぐルールコヒーレンス)を参照。

<a name="型システムと推論関連"></a>

### 型推論

- **Hindley–Milner 型推論（HM）** — 式から集めた制約を単一化し、多相型を推論する方式。Reml の型推論は Algorithm W を基礎に、トレイトや効果の制約も扱う。 [型推論の基本ステップ](../../../spec/values/type-inference.md#c1-型推論の基本ステップhindley-milnerベース)
- **ランク1多相（Rank-1 Polymorphism）** — 全称量化を型スキームの最外側に置く多相性。Reml の推論による量化はこの形を取る。引数や戻り値に多相関数の型を持たせるときは、`fn<U>(U) -> U` のように量化を明示する。 [型変数とスコープ](../../../spec/values/type-inference.md#a3-型変数とスコープジェネリクス)
- **型スキーム（Type Scheme）** — `∀a. a -> a` のように、型に含まれる変数を全称量化した表現。使うたびに量化した変数を具体化できる。 [型変数とスコープ](../../../spec/values/type-inference.md#a3-型変数とスコープジェネリクス)
- **一般化 (Generalization)** — 型や制約に含まれる型変数のうち、周囲の型環境に依存しない変数を全称量化し、再利用可能な型スキームを作る処理。適用条件は[C.3](../../../spec/values/type-inference.md#c3-値制限value-restriction-安全のための制限)を参照。
- **具体化 (Instantiation)** — 型スキームの量化変数を新しい型変数へ置き換え、利用箇所ごとの型を得る処理。その型変数への制約は、以後の型推論で解決する。[C.1](../../../spec/values/type-inference.md#c1-型推論の基本ステップhindley-milnerベース)を参照。
- **単一化・合一 (Unification)** — 型変数への代入を求め、2つの型を一致させる処理。一致させられない型の組合せは型エラーになる。[C.1](../../../spec/values/type-inference.md#c1-型推論の基本ステップhindley-milnerベース)を参照。
- **値制限 (Value Restriction)** — 束縛を一般化して多相的に再利用できる条件を、安全性のために制限する規則。効果や可変性、右辺の式を考慮する。規範と実装設定による厳密度の違いは[C.3](../../../spec/values/type-inference.md#c3-値制限value-restriction-安全のための制限)を参照。
- **双方向型付け (Bidirectional Typing)** — 式から型を推論する処理と、期待する型に照らして式を検査する処理を使い分ける方式。Reml では型注釈や引数の期待型が、検査と診断の手がかりになる。[C.2](../../../spec/values/type-inference.md#c2-プログラマの型指定の強さ剛性と柔軟性)と[C.4.2](../../../spec/values/type-inference.md#c42-ガイドされる関数の型チェック)を参照。

<a name="効果システムと安全性"></a>

### 効果とハンドラ

- **代数的効果 (Algebraic Effects)** — 操作の発生を `perform` で表し、その操作をどう処理するかをハンドラに分ける仕組み。[効果と安全性](../../../spec/control/effects.md)と[効果と型推論の接続](../../../spec/control/effects.md#c6-副作用effectシステムへの接続)を参照。
- **効果タグ (Effect Tag)** — `io`、`panic` など、起こり得る作用を分類する名前。タグの集合を `Σ` と表し、関数型では `A -> B !{io, panic}` のように記す。[B](../../../spec/control/effects.md#b-効果effectsの分類とタグ)を参照。
- **効果行（Effect Row）** — 関数の呼び出しなどで発生し得る効果を型として表す。効果行が開いている場合は、既知の効果に加え、未確定の部分を行変数で表す。 [効果と型推論の接続](../../../spec/control/effects.md#c6-副作用effectシステムへの接続)
- **効果ハンドラ (Effect Handler)** — `handle ... with ...` で操作を捕捉し、その処理と計算の再開方法を定めるもの。適用後に残る効果は、対象計算の効果から実際に捕捉した効果を取り除き、操作節や `return` 節が発生させる効果を加えて求める。捕捉は操作の identity と対象計算の範囲に基づいて判定し、タグ名が同じ別の効果まで除去しない。[E.2.2](../../../spec/control/effects.md#effect_emission_and_latent_set)と[属性による効果検査](../../../spec/control/effects.md#43-handlerと残余効果)を参照。
- **`@pure` 属性** — 関数や DSL エクスポートに純粋性を要求する属性。ハンドラによる完全な捕捉と残余効果も判定に関わる。属性の正準契約は[属性契約](../../../spec/compile-time/attributes.md)、効果の判定は[E.2.3](../../../spec/control/effects.md#e23-handles-と契約検査)を参照。

<a name="所有権とリソース管理"></a>

### 所有権・借用・失敗制御

- **所有権 (Ownership)** — 値や資源を保持し、その利用・移譲・解放に責任を持つ関係。FFIの公開 `Ownership` は `Borrowed`・`Owned`・`Transferred` の3モードを区別する。個別の操作で誰が保持し、いつ責務が移るかは[std.interop §1.4](../../../libraries/std/interop/reference.md#14-高水準-stdinteropffi--stdinteropresource)と[§4.3](../../../libraries/std/interop/reference.md#43-所有権境界)を参照。
- **借用（Borrow）** — 所有権を移さず、定められた範囲で値にアクセスすること。`&T` が読み取り、`&write T` または `&mut T` が読み書きの借用を表す。`Ref.borrow` などの互換操作は取得時点の値を返す。 [参照型](../../../spec/values/values-and-types.md#関数型と参照型) [Ref の契約](../../../libraries/std/collections/reference.md#18-stdcollectionsref)
- **共有借用 (Shared Borrow)** — 借用先を変更せずに読むための参照。同じ対象への可変借用と有効期間が重なる場合は競合する。参照を借りることと、`clone_ref` で共有所有者を増やすことは別の操作である。[値・式・型の案内](../../../spec/README.ja.md#値式型)と[std.collections §18](../../../libraries/std/collections/reference.md#18-stdcollectionsref)を参照。
- **可変借用 (Mutable Borrow)** — 借用先を更新するための `&write T` または `&mut T` によるアクセス。規定した期間に同じ対象へ競合する借用を置けない。Refの格納値を置き換える操作は `Ref.set` を参照。[値・式・型](../../../spec/README.ja.md#値式型)と[std.collections §18](../../../libraries/std/collections/reference.md#18-stdcollectionsref)を参照。
- **借用検査 (Borrow Checker)** — 参照の有効期間、競合するアクセス、移動・解放との整合性を静的に確認する処理。Remlのメモリ証明には、単一関数内の規定した部分集合という適用範囲がある。FFIの実行時検証や監査記録と、その静的保証を区別する。[値・式・型の案内](../../../spec/README.ja.md#値式型)と[std.interop §1.4](../../../libraries/std/interop/reference.md#14-高水準-stdinteropffi--stdinteropresource)を参照。
- **ライフタイム (Lifetime `'a`)** — 参照や借用先の値を利用できる期間。ここでの `'a` は期間を説明する記号である。FFIでは `lifetime = "call"` 等の属性やcallbackの有効範囲で条件を表す。呼出しを越えて保持する場合は、所有権移譲と解放の契約を確認する。[所有権属性](../../../spec/boundaries/native-interop.md#45-ffi)と[std.interop §4.4](../../../libraries/std/interop/reference.md#44-安全性要件)を参照。
- **所有権移動 (Move Semantics)** — 値を保持する責務を、別の束縛や受取り側へ移すこと。メモリ証明の状態遷移では、移動元は明示的に再初期化するまで使えない。共有所有者を増やすcopy/retainや、失敗時に元のhandleを返すFFIのtransfer契約とは区別する。[値・式・型](../../../spec/README.ja.md#値式型)と[std.interop §1.4](../../../libraries/std/interop/reference.md#14-高水準-stdinteropffi--stdinteropresource)を参照。
- **解放責務 (Drop)** — 保持している資源を、契約で定めた終端で解放する責務。共有値では最後の所有者の解放、一意所有のhandleではcloseや移譲の成否を区別する。FFIのrelease callbackと、スコープ脱出時に処理する `defer` の条件は[std.interop §1.4](../../../libraries/std/interop/reference.md#14-高水準-stdinteropffi--stdinteropresource)と[D.3](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)を参照。
- **短絡型 (Try Types)** — `try` による失敗の早期伝播を支える型。Remlの対象は `Result<T, E>` と `Option<T>` に限る。最内の関数・lambdaの返却型と合わせて使い、Resultのerror型を暗黙に変換しない。内部のTry相当インターフェイスを任意の利用者型へ拡げて解釈しない。[std.errors §4](../../../libraries/std/errors/reference.md#4--伝播演算子)を参照。
- **非安全ブロック (unsafe block)** — `unsafe { … }` により、unsafe操作を行う境界を明示する構文。操作ごとの前提条件や、checked APIの実行時検証は引き続き適用される。構文・効果は[D.1](../../../spec/boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)、raw APIの条件とエラーは[std.interop §9](../../../libraries/std/interop/reference.md#9-stdinteropcraw)を参照。
- **安全境界 (Safety Boundary)** — unsafe操作やFFIで、呼出し側と処理系が満たす前提を明示する境界。unsafeブロック、能力検証、raw APIの検査を区別する。[非安全ブロックの定義](#所有権とリソース管理)、[D.1](../../../spec/boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)、[std.interop](../../../libraries/std/interop/reference.md)を参照。

<a name="標準ライブラリにおける-unicode-とテキスト処理"></a>
<a name="unicode-とテキスト処理"></a>

## ソースと Unicode

### 文字列と文字の単位

- **`string` / `&string`** — `string` は不変の UTF-8 文字列を表すソースの基本型で、`&string` はその借用。MIR の型トークンには `Str` を使う。ソースで `String` や `Text` を使う場合は、同名の利用者定義へ解決される。 [基本型の正準名](../../../spec/values/values-and-types.md#a1-プリミティブ基本型) [ソースと MIR の表記](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)
- **Unicode 3層モデル (Byte / Char / Grapheme)** — テキストを、符号化されたバイト列、Unicodeスカラー値の列、拡張書記素クラスタの列として扱い分けるモデル。長さ・位置・切出しに使う単位はAPIごとに確認する。例えば `e` と結合アクセント `U+0301` の列は、UTF-8では3バイト、スカラー値では2個、書記素クラスタでは1個になる。[テキストと Unicode §1](../../../spec/values/text-and-unicode.md#1-文字モデルの基本概念-core-concepts)と[std.text §5.2](../../../libraries/std/text/reference.md#52-stdtextstring-の-scalar-index-契約)を参照。
- **Unicode スカラー値（Unicode Scalar Value）** — コードポイントのうち、サロゲート範囲 `U+D800`〜`U+DFFF` を除いた値。Reml の `char` は一つのスカラー値を表す。 [文字モデル](../../../spec/values/text-and-unicode.md#1-文字モデルの基本概念-core-concepts)
- **拡張書記素クラスタ (Extended Grapheme Cluster)** — 結合文字や絵文字の並びを、人間が1文字として扱う単位へまとめたもの。1つ以上のスカラー値から成り、境界はUAX #29に従う。クラスタ数と端末上の表示幅は異なるため、幅は `display_width` の契約を確認する。診断の位置情報の単位も出力形式ごとに確認する。[std.textのUnicode操作](../../../libraries/std/text/reference.md#5-正規化ケース変換幅調整)と[CLI診断形式](../../guides/tooling/diagnostic-format.md#stable-diagnostic-wire-400)を参照。
- **Unicode 正規化 (NFC/NFD/NFKC/NFKD)** — 文字の合成・分解や互換文字の置換を、選んだ形式に従って行う処理。NFC/NFDは正準等価性、NFKC/NFKDは互換等価性も扱う。一般の文字列に形式を指定する操作と、識別子にNFCを要求する規則を区別する。[std.textの正規化API](../../../libraries/std/text/reference.md#5-正規化ケース変換幅調整)と[A.3](../../../spec/source/source-text.md#a3-識別子とキーワード)を参照。
- **GraphemeIndex / CpIndex** — 拡張書記素やコードポイントの境界を索引づけする名称。パーサーの `Input` は内部に境界のキャッシュを持てる。公開の検索操作 `std.text.find` は UTF-8 のバイト位置を返す。書記素単位の検索は設計上の `find_grapheme` として記載されている。 [パーサーの入力と位置](../../../libraries/std/parse/reference.md#6-入力モデルとスパン) [文字列検索の契約](../../../libraries/std/text/reference.md#6-検索置換ビルダー)

### 識別子と表示上の安全性

- **XID_Start / XID_Continue** — 識別子の先頭・後続に使える文字を定めるUnicodeのプロパティ。Remlの識別子はこれらを基礎に、先頭の `_`、文脈が許す結合文字、NFCの条件を持つ。許容集合と絵文字・bidi制御文字の扱いは[A.3](../../../spec/source/source-text.md#a3-識別子とキーワード)、文字分類APIは[std.text](../../../libraries/std/text/reference.md#識別子文字文字位置文書描画)を参照。
- **Unicode 識別子プロファイル (Unicode Identifier Profile)** — 識別子に使える文字の集合を選ぶ規則。Reml ソースの規則と DSL パーサーの字句プロファイルはそれぞれの契約で指定する。文字の条件は[A.3](../../../spec/source/source-text.md#a3-識別子とキーワード)、型付き設定と互換表現は[std.parse §7.3](../../../libraries/std/parse/reference.md#73-標準拡張ネームスペース)を参照。
- **Bidi 制御文字攻撃** — 表示方向を変える Unicode 制御文字を使い、ソースの見た目と字句の並びをずらす攻撃。Reml は識別子、キーワード、演算子、数値リテラルに含まれる制御文字を拒否し、文字列やコメントに含まれる場合は警告する。 [ソースにおける扱い](../../../spec/source/source-text.md#2-文字列リテラルとソースコードでの扱い-source-representation--literals)
- **confusable 文字** — 見た目が似ている異なる文字。識別子では混在する書記体系等を検査し、混同の可能性を警告する。現行frontendの対象となる混在検査は `W6101` / `unicode.confusable` で報告するが、一意な正規文字への自動置換を保証するものではない。[文字列リテラル](../../../spec/source/source-text.md#2-文字列リテラルとソースコードでの扱い-source-representation--literals)と[std.textのセキュリティ方針](../../../libraries/std/text/reference.md#7-セキュリティと運用)を参照。

## パーサー実行モデル

### パーサー、入力、実行設定

- **パーサーコンビネーター** — 小さなパーサーを合成し、より大きな構文を解析するパーサーを作る手法。Reml では `std.parse` の操作で `Parser<T>` を組み立てる。[std.parse](../../../libraries/std/parse/reference.md)を参照。
- **`Parser<T>`** — 型 `T` の値を解析する、不透明なパーサー値。パーサーIDと実行処理を共有所有し、コピーしても同じIDを保つ。公開された関数ポインタ型の別名ではない。[std.parse §5](../../../libraries/std/parse/reference.md#5-主要型)を参照。
- **`RunConfig`** — 全入力の消費、メモ化、再帰の安全弁、観測、ロケール等をまとめる不透明な実行設定。既定値の取得や型付き更新APIで生成する。[std.parse §7](../../../libraries/std/parse/reference.md#7-実行設定)を参照。
- **`RunConfig.extensions`** — モジュール固有のオプションを保持する拡張領域。通常の字句・回復・上限設定には型付きAPIを使い、互換decodeや内部の文字列key表現と区別する。[std.parse §7.3](../../../libraries/std/parse/reference.md#73-標準拡張ネームスペース)を参照。
- **`Span`** — ソース内の範囲を開始位置と終了位置で表す値。通常のパーサーspanは半開区間で、AST等の位置付けに使う。位置の単位と生成元ごとの契約は[std.parse §6](../../../libraries/std/parse/reference.md#6-入力モデルとスパン)を参照。
- **`SpanTrace`** — 解析の範囲や進行の履歴を診断補助として残す仕組み。`trace` 設定で観測を有効にする。設定と観測の範囲は[std.parse §7.2](../../../libraries/std/parse/reference.md#72-公式スイッチと既定値)を参照。

<a name="構文と解析技術"></a>

### 消費、コミット、結果

- **`Reply<T>`** — パーサーの成功 `Ok` または失敗 `Err` を表す結果。成功・失敗のどちらにも `consumed` と `committed` が付く。`consumed` は入力の消費、`committed` はコミット済みかを示す。公開契約はこれらの意味とペイロードであり、ビット配置ではない。[std.parse §5](../../../libraries/std/parse/reference.md#5-主要型)と[§8.2](../../../libraries/std/parse/reference.md#82-消費コミットの意味論)を参照。
- **`ParseResult<T>`** — ランナーが利用者へ返す最終結果。解析中の消費やコミットを表す `Reply<T>` とは、返す境界が異なる。 [ランナー API](../../../libraries/std/parse/reference.md#83-ランナー-api)
- **空成功 (Empty Success)** — 入力を消費せずに成功すること。空成功が起きるパーサーを無制限に繰り返すと前進しないため、`many` 系では検出して失敗させる。[std.parse §8.1](../../../libraries/std/parse/reference.md#81-基本-combinator-の最小面)を参照。
- **消費と非消費 (Consumed / Unconsumed)** — `consumed` が示す、入力位置を前進させたかどうかの区別。`or_else` は非消費かつ未コミットの失敗だけで右枝を試す。未コミットの消費を巻き戻す `attempt` の例外も含め、[std.parse §8.1](../../../libraries/std/parse/reference.md#81-基本-combinator-の最小面)と[§8.2](../../../libraries/std/parse/reference.md#82-消費コミットの意味論)を参照。
- **`cut` / コミット** — 失敗を `committed=true` として確定し、別の候補への切替を抑える操作。入力の消費とは別の状態である。[std.parse §8.2](../../../libraries/std/parse/reference.md#82-消費コミットの意味論)を参照。
- **先読み (Lookahead)** — 解析を試した後で入力位置を元へ戻す操作。`lookahead` は成功時に値とspanを返し、入力位置を元へ戻して `consumed=false`、`committed=false` とする。失敗時も入力位置を戻すが、子parserのコミット状態は保持する。[std.parse §8.1.7](../../../libraries/std/parse/reference.md#817-lookahead反復map文字除外-api)を参照。
- **`recover` 戦略** — 解析失敗後に同期点まで進み、代わりの値等を使って解析を続ける回復方法。同期点に届かない場合や空成功する同期パーサーの扱いは[std.parse §8.1](../../../libraries/std/parse/reference.md#81-基本-combinator-の最小面)を参照。
- **`ParseError`** — パーサーが生成する不透明な解析失敗情報。失敗位置、期待候補などを診断へ投影する。消費とコミットの状態は `Reply<T>` で確認する。 [主要型](../../../libraries/std/parse/reference.md#5-主要型) [診断への変換](../../../libraries/std/errors/reference.md#86-parse-連携と-diagnostics-正規化)
- **期待集合 (Expected Set)** — 失敗した位置で何が現れると解析を続けられるかを示す候補の集合。トークン、キーワード、規則名、文字クラス等を診断の説明に使う。[std.parse](../../../libraries/std/parse/reference.md)と[診断の基本モデル](../../../libraries/std/errors/reference.md)を参照。
- **最遠位置原則 (Farthest-First)** — 解析候補の失敗情報を合成するとき、入力の最も先まで進んだ位置を優先する方針。同じ位置では期待集合を合成する。commitにより候補の探索自体を止める規則とは区別する。[std.parse §15.4](../../../libraries/std/parse/reference.md#154-構造化診断契約)と[§8.2](../../../libraries/std/parse/reference.md#82-消費コミットの意味論)を参照。

### 演算子の解析

- **Pratt パーサー** — 演算子の結合力を比較して、前置・中置・後置の式を解析する方式。演算子の結合規則を説明する用語であり、Reml の公開builderの契約は[std.parse §16](../../../libraries/std/parse/reference.md#16-stdparseop)で確認する。
- **結合力 (Binding Power)** — 演算子がどの程度強く式を結び付けるかを比較する値。優先順位と結合方向は区別して扱う。[std.parse §16](../../../libraries/std/parse/reference.md#16-stdparseop)を参照。
- **演算子優先度 (Operator Precedence)** — 式の中で、どの演算子を優先してオペランドと結び付けるかを決める規則。同じ優先度での結合方向はFixityで指定する。[std.parse §16](../../../libraries/std/parse/reference.md#16-stdparseop)を参照。
- **Fixity（演算子の形式と結合方向）** — 前置・後置・中置等の形式と、中置演算子の左結合・右結合・非結合を指定する分類。シンボルの記法は[演算子ビルダー DSL](../../../libraries/std/language-api-context.md#21-opbuilder-dsl)、builderの意味は[std.parse §16](../../../libraries/std/parse/reference.md#16-stdparseop)を参照。
- **非結合演算子 (Non-associative Operator)** — 同じ優先度で連鎖させることを認めない演算子。例えば `<` を非結合とした場合の `a < b < c` が該当する。現行のoperator-chain evaluatorは `parse.operator.non_associative_chain` で拒否する。[std.parse §16](../../../libraries/std/parse/reference.md#16-stdparseop)を参照。
- **OpBuilder DSL** — 旧トークン表DSLの互換builder。優先度、Fixity、演算子のトークンを登録してパーサーを構築する。演算子パーサーが返す関数を使う正準経路は `PrecedenceBuilder` として分けて読む。[std.parse §16.3](../../../libraries/std/parse/reference.md#163-初期-api-範囲)を参照。

<a name="パフォーマンスと最適化"></a>

### メモ化と再帰

- **メモ化 (Memoization)** — 計算結果を保存し、同じ条件で計算するときに再利用する方法。パーサーではPackratの基礎になる。[パーサー実行モデル](#パーサー実行モデル)と[std.parse](../../../libraries/std/parse/reference.md)を参照。
- **Packrat パース** — パーサーIDと入力位置をキーに解析結果を再利用し、同じ解析の繰返しを減らす方法。利用の切替と既定値は[std.parse §7](../../../libraries/std/parse/reference.md#7-実行設定)を参照。
- **左再帰サポート** — 入力を進めず同じ規則へ戻る左再帰に対する制御。`left_recursion` は無限再帰への安全弁であり、通常の演算子文法は `precedence` 等へ変換する方針で読む。[std.parse §7.2](../../../libraries/std/parse/reference.md#72-公式スイッチと既定値)を参照。
- **seed-growing 左再帰** — 初期の解析結果を種として再評価し、より先まで読める結果へ更新する手法。前進しなくなれば終了する。メモ化と組み合わせて左再帰を制御する。Reml の通常利用の方針は[std.parse §7.2](../../../libraries/std/parse/reference.md#72-公式スイッチと既定値)を参照。
- **トランポリン (Trampoline)** — 再帰的な呼出しを一度に積み重ねず、次の処理をループで順に実行する手法。呼出しスタックの消費を抑えるために使う。パーサーの実行契約は[std.parse §8.3](../../../libraries/std/parse/reference.md#83-ランナー-api)を参照。

### 逐次解析の供給制御

- **`DemandHint`** — 分割入力の供給を調整するためのヒント。不透明な値として提供され、サイズ等の内部情報を公開レコードのフィールドとして仮定しない。[std.parse §12](../../../libraries/std/parse/reference.md#12-stdparsestream)を参照。
- **`FlowController`** — 移行期のストリーミングガイドで使われた、入力供給と解析の進行を調整する制御モデルの名称。現在の公開操作と継続の契約は[std.parse §12](../../../libraries/std/parse/reference.md#12-stdparsestream)を参照する。

## 実行環境と並行処理

- **実行エンジン** — 型付き MIR を入力に取る実行方式。公開 CLI の指定は `aot`、`llvm_jit`、`cranelift_jit`、`mir`。 [エンジンと実行条件](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)
- **実行プロファイル** — `normal` や `deterministic` など、エンジンを動かす条件の指定。 [エンジンと実行条件](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)
- **ランタイムプロファイル** — `profile.*` の API と提供元を利用するために解決する独立パッケージの契約。 [実行環境の概要](../execution/README.ja.md#ランタイムプロファイル)

<a name="ランタイムと-capability"></a>
<a name="実行時システムと-capability"></a>

### Capability と提供元

- **Capability（権限・機能）** — 実行環境の機能と、その利用に必要な許可を照合するための識別単位。効果タグが計算で起こり得る作用を表す一方、Capability の要求は利用に必要な ID と段階を示す。 [Capability の同一性と実行時の照合](../../../spec/control/effects.md#42-capability-identity)
- **Capability Registry** — GC、I/O等の機能の識別子、実装ハンドル、記述情報を登録・照会するレジストリ。Stageや効果、提供者の情報を診断・監査へ渡す。[std.system §21](../../../libraries/std/system/reference.md#21-stdsystemruntime-capabilityregistry)を参照。
- **Capability Handle** — 機能の種類と、その実装を包む値。`CapabilityHandle` は `Io` 等のcaseを持つ和型で、各caseのtypedハンドルは不透明な型である。利用者は種類を区別できるが、内部の関数テーブルやメモリ配置には依存しない。[std.system §21.1](../../../libraries/std/system/reference.md#211-capabilityhandle)を参照。
- **Capability Stage（`StageId`）** — 機能の成熟度。公開値は `Experimental`、`Beta`、`Stable` の順で、必要な段階は `StageRequirement` が示す。`Experimental` の機能は明示的に有効にする。 [Stage と Capability の検証](../../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)
- **StageRequirement** — 必要なStageを指定する値。`StageRequirement.Exact` は、指定した段階との一致を要求する。`StageRequirement.AtLeast` は、指定した段階以上を要求する。公開の順序は `Experimental < Beta < Stable`。[std.system §22](../../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)を参照。
- **SecurityCapability** — セキュリティ機能の実装を表す不透明なハンドル。署名・許可・隔離等を記述する `CapabilitySecurity` という検証条件のrecordとは区別する。[std.system §21.1](../../../libraries/std/system/reference.md#211-capabilityhandle)と[§24](../../../libraries/std/system/reference.md#24-stdsystemruntime-security--sandbox-契約)を参照。
- **RuntimeCapability / TargetCapability** — 能力を識別する文字列に、用途に応じた名前を付けた型alias。`RuntimeCapability` は実行系のregistryで観測する能力を表す。`TargetCapability` はコンパイル先が保証する能力を表す。既知の名前は閉じた列挙ではなく、拡張できる語彙である。取得時点の集合と、取得後の環境変更を区別する。[std.system §22](../../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)を参照。
- **SandboxProfile** — 実行制限や隔離方針を記述するプロファイル。`CapabilitySecurity.sandbox` で任意の検証条件として参照され、registryと監査の情報を整合させる。[std.system §24](../../../libraries/std/system/reference.md#24-stdsystemruntime-security--sandbox-契約)を参照。
- **RuntimeBridge** — 外部の実行基盤をReml実行系へ接続する契約。descriptorでStage、必要なCapability・効果、対象profile、監査要件を記述する。ブリッジの存在だけでホットリロード対応を保証しない。[std.system §30](../../../libraries/std/system/reference.md#30-stdsystemruntime-runtime-bridge)を参照。
- **RuntimeBridgeRegistry** — 登録済みブリッジを管理する内部レジストリ。`register_bridge`・`acquire_bridge` はcompiler/runtime間の内部操作であり、利用者は `describe_bridge` 等の公開facadeから情報を得る。[std.system §30](../../../libraries/std/system/reference.md#30-stdsystemruntime-runtime-bridge)を参照。
- **RuntimeBridgeReloadSpec** — ブリッジの再読込指定に使う不透明型。現在のproviderには構築経路がなく、取得したhandleの `reload` は `None` である。詳細な再読込形式や操作は接続時の契約として定める。[std.system §30](../../../libraries/std/system/reference.md#30-stdsystemruntime-runtime-bridge)を参照。
- **RunConfigTarget** — ターゲット設定の説明で、OS・ABI・Capability等をまとめたモデルを指す名称。`RunConfig.extensions["target"]` とbridgeの照合は[std.system §30.1](../../../libraries/std/system/reference.md#301-bridge-と-target-の責務境界)を参照。
- **PlatformInfo** — プラットフォームのOS・アーキテクチャ・familyを表す、field非公開の不変snapshot。`platform_info()` が返し、能力の集合は別の照会で得る。[std.platform §3.6](../../../libraries/std/platform/reference.md#36-env)と[std.system §22](../../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)を参照。
- **StreamSignal** — ストリーミングとbridgeの運用説明で使う状態通知モデルの名称。供給待ちや再開等の通知を監査へ結び付ける。この設計上の名称と内部FFIの通知表現を、Remlの公開recordや `RuntimeBridgeHandle` の公開methodだと仮定しない。[現在のストリーミング操作](../../../libraries/std/parse/reference.md#12-stdparsestream)と[bridgeの公開境界](../../../libraries/std/system/reference.md#30-stdsystemruntime-runtime-bridge)を参照。

<a name="非同期実行と-ffi"></a>

### 非同期計算と実行方針

FFI の借用と資源の寿命は[所有権・借用・失敗制御](#所有権借用失敗制御)を参照してください。

- **`Future<T>` / `Poll<T>`** — `Future<T>` は、結果の型が `T` である非同期計算を表す値。ポーリングは、完了した `Ready` と、まだ待機中の `Pending` を区別する方式で、その結果を `Poll<T>` と呼ぶ。実装内部のpoll表現と、Remlから呼べる操作を区別する。taskへの起動や合成は[std.concurrency §9](../../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)と[§10](../../../libraries/std/concurrency/reference.md#10-stdconcurrencytask-高度な非同期パターン)を参照。
- **`SchedulerHandle` / `Task`** — `SchedulerHandle` は実行を管理するschedulerの不透明な共有ハンドルである。`Task<T>` は起動した計算を追跡する値である。`spawn` は既定schedulerを使い、明示schedulerを受ける操作とは分けて扱う。登録されていないhandleや失効したhandleを既定値へ置き換えない。[std.concurrency §9](../../../libraries/std/concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)を参照。
- **バックプレッシャー (Backpressure)** — 下流の処理速度や要求量に合わせ、供給量・待機・破棄を制御する仕組み。上限到達時の動作や損失の記録は、channel、stream、実行方針ごとの契約に従う。[std.concurrency §7](../../../libraries/std/concurrency/reference.md#7-stdconcurrencystream-stdcollectionsiter-との接続)と[§11](../../../libraries/std/concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)を参照。
- **`ExecutionPlan`** — 逐次・並列・streamingの実行戦略、失敗の伝播、scheduler、backpressureをまとめる設定値。処理の接続関係を表す `ExecutionGraph<I, O>` とは役割が異なる。[std.concurrency §11](../../../libraries/std/concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)と[DSL と実行グラフ](#dsl-と実行グラフ)を参照。
- **`Codec`** — channelの送信型 `S` と受信型 `R` の変換を保持する `Codec<S, R>`。正準形は不透明なcodecであり、任意のencode/decode/validate関数を持つ公開recordではない。現行の互換入口は文字列の `"identity"` に限定され、型付きの生成関数は公開前の契約として区別する。[std.concurrency §14.2](../../../libraries/std/concurrency/reference.md#142-channel-representative-contract)を参照。
- **`RetryPolicy`** — 再試行の設定値。試行の最大回数、待機時間を決める `BackoffStrategy`、失敗を再試行するかの判定をまとめる。`retry` へ渡すのは、試行ごとにFutureを作る関数である。`retry` は `max_attempts >= 1` を要求する。[std.concurrency §10](../../../libraries/std/concurrency/reference.md#10-stdconcurrencytask-高度な非同期パターン)を参照。

## 標準ライブラリの利用

<a name="標準ライブラリと反復子"></a>

### 反復子と収集

- **`Iter<T>`** — 要素を必要に応じて生成する単方向の遅延列。変換を連結した後、収集やfold等の終端操作が要素を要求する。供給元やcallbackの効果は操作の契約に従って伝搬する。[std.collections §2](../../../libraries/std/collections/reference.md#2-itert-の性質)を参照。
- **`Collector<T, C>`** — 要素 `T` を受け取り、完了値 `C` を構築するための公開trait。生成、容量指定、要素追加、完了を定め、失敗型は関連型 `Error` で表す。単一のruntimeビルダー値型ではない。[std.collections §5.2](../../../libraries/std/collections/reference.md#52-collector-契約)を参照。
- **遅延評価 (Lazy Evaluation)** — 値が必要になるまで計算を遅らせる方式。`Iter` では変換を組み立てただけではcallbackを評価せず、終端操作が要求する要素を順に計算する。操作に渡す引数式は通常の呼び出し順で評価する。[std.collections §2](../../../libraries/std/collections/reference.md#2-itert-の性質)と[§6](../../../libraries/std/collections/reference.md#6-パイプラインと短絡)を参照。

### ネットワーク

- **`std.net`** — URL、HTTP、socket、名前解決を扱う標準ライブラリ。URLの構文解析・構築は純粋な操作であり、接続・送受信等にはnet効果と必要なCapabilityを要求する。非同期実行や再試行の方針はconcurrencyの契約と合わせて読む。[std.net §1〜§4](../../../libraries/std/net/reference.md#1-位置付け)を参照。
- **Url / UrlParts** — `Url` は正規化済みURL、`UrlParts` はURLを構築するための入力情報を表す。scheme・host・path・port等の規則を満たさない入力は `UrlError` となる。構文上有効であることと、宛先へ接続できることは別である。[std.net §5](../../../libraries/std/net/reference.md#5-stdneturl)を参照。
- **NetError / HttpError / UrlError** — `NetError` は通信の共通失敗、`HttpError` はHTTPの失敗、`UrlError` はURLの解析・構築の失敗を表す型。`Result` と診断用の識別子で原因を保持し、失敗の層を分ける。再試行の可否はerror情報と呼出し側のpolicyで判断する。[std.net §6](../../../libraries/std/net/reference.md#6-stdnethttp)と[§9](../../../libraries/std/net/reference.md#9-neterror)を参照。
- **TcpStream / TcpListener** — `TcpStream` はTCPの接続済みbyte stream、`TcpListener` は接続を受け付けるlistenerを表す。streamの読書き、listenerのaccept、shutdown、closeは別の操作である。互換std面と明示importするruntime profile面も分けて読む。[std.net §7](../../../libraries/std/net/reference.md#7-stdnetsocket-tcp)を参照。
- **UdpSocket** — UDPの送受信に使うsocket資源のhandle。受信した1件のデータは、byte列と送信元peerを持つ別の `Datagram` 値で表す。socketの寿命と受信値の所有を区別する。[std.net §8](../../../libraries/std/net/reference.md#8-stdnetsocket-udp)を参照。

<a name="エラー処理と診断システム"></a>

## 診断と監査

- **`Diagnostic`** — エラーや警告の内容、位置、補足や修正提案を保持する報告単位。構造を組み立てた診断値は CLI や LSP などで表示できる。 [診断の基本モデル](../../../libraries/std/errors/reference.md#81-diagnostic-完全構造) [出力と監査](../../../libraries/std/system/reference.md#34-stdsystemdiagnostics-cli-診断と監査)
- **Severity / SeverityHint** — 診断の重要度と対応方針のヒント。公開 `Severity` は `Error`・`Warning`・`Info`・`Hint`、`SeverityHint` は `Rollback`・`Retry`・`Ignore`・`Escalate` であり、別の分類である。[std.errors §8.1](../../../libraries/std/errors/reference.md#81-diagnostic-完全構造)を参照。
- **`DiagnosticDomain`** — 診断を解析・型・効果・ターゲット等の領域へ分類する公開の列挙型。`Parser`・`Type`・`Effect` 等の正準caseは[std.errors §8.2](../../../libraries/std/errors/reference.md#82-diagnosticdomain-と拡張語彙)に従う。コンパイラ内部の分類や自由形式metadataを、この型の追加caseとはみなさない。
- **FixIt** — ソースの特定範囲への挿入・置換・削除を表す修正提案。`Insert`・`Replace`・`Delete` を持つ。提案の存在は自動適用の許可を意味せず、適用前にsourceの版・hash・範囲等を検証する。[std.errors §8.1](../../../libraries/std/errors/reference.md#81-diagnostic-完全構造)と[CLI stable wire](../../guides/tooling/diagnostic-format.md#stable-diagnostic-wire-400)を参照。
- **`AuditEnvelope`** — 診断やログに関連付ける監査情報をまとめたrecord。`audit_id` は事象の識別子、`change_set` は変更単位、`capability` は関連する能力、`metadata` は拡張情報を表す。監査情報の値であり、出力先そのものではない。[std.system §6](../../../libraries/std/system/reference.md#6-stdsystemaudit-auditenvelope)を参照。
- **`AuditSink`** — `Diagnostic` を受け取り、監査出力の成功または `AuditError` を返す関数型。ファイル・CLI・LSP等への具体的な送出処理を抽象化する。正準署名は `fn(Diagnostic) -> Result<(), AuditError>`。[std.system §8](../../../libraries/std/system/reference.md#8-stdsystemaudit-auditerror-と-auditpolicy)を参照。

<a name="dslエコシステムツール"></a>

## DSL・拡張・開発ツール

### DSL と実行グラフ

- **DSL（Domain-Specific Language）** — 特定の領域の語彙と規則を持つ言語。Reml はパーサーの合成と DSL の公開・連携を支援する。 [DSL の公開宣言](../../../spec/boundaries/dsl.md#dsl-entry-declaration) [設計指針](project-purpose.md#32-エコシステム統合とdslファーストアプローチ)
- **`@dsl_export` 属性** — DSLの公開入口にカテゴリ、version、許容効果、必要Capability等のmetadataを付与する属性。discovery用descriptorの公開は、DSL本体の実行許可とは別である。[DSL 公開宣言](../../../spec/boundaries/dsl.md#dsl-entry-declaration)と[拡張プラグインの共通ランタイム契約 §1.4](../../../libraries/plugins/extension-plugin-runtime.md#14-dsl-export-discovery-contract)を参照。
- **型付き実行グラフ（`ExecutionGraph<I, O>`）** — `std.concurrency.plan` の関数で組み立てる、入出力と処理間の依存関係を型で表したグラフ。実行方針は `ExecutionPlan` が表す。 [型付き実行グラフ](../../../libraries/std/language-api-context.md#b8-型付き実行グラフ) [旧 conductor からの移行](../../guides/dsl/conductor-pattern.md)
- **`@cfg` 条件分岐** — ターゲット等の条件に応じて宣言や処理を選定する属性。runtimeの通常のif分岐とは役割が異なり、選定用の環境と条件評価の契約に従う。`all`・`any` は左から短絡し、複数属性はANDとして扱う。[属性契約 §4.1](../../../spec/compile-time/attributes.md#41-cfg)を参照。

<a name="セキュリティと安全性"></a>

### プラグインと拡張性

- **プラグイン (Plugin)** — Capabilityとruntime policyの管理下で、標準APIの通常利用を越える能力を追加する配布単位。Remlのコア構文を拡張するものではなく、manifest・registry・CLIを通して有効化する。packageとの境界と現在の実行モデルは[拡張プラグインの共通ランタイム契約 §1](../../../libraries/plugins/extension-plugin-runtime.md#1-用語と境界)を参照。
- **プラグインメタデータ (Plugin Metadata)** — pluginのID・version・要求Capability・artifact・ABI・target・検証情報等を表すデータ。manifest、registry、bundle、監査の間で、同じpluginとartifactを追跡するために使う。metadataを解決できることと、実行を許可されることは別である。[拡張プラグインの共通ランタイム契約 §2](../../../libraries/plugins/extension-plugin-runtime.md#2-配布アーティファクトマニフェスト)を参照。
- **サンドボックス (Sandbox)** — plugin等の実行資源や外部アクセスを、policyに基づいて制限する環境・仕組み。CPU・memory・network・file等の最低要件はCapability classとprofileの組合せで定まる。[拡張プラグインの共通ランタイム契約 §4.2〜§4.3](../../../libraries/plugins/extension-plugin-runtime.md#42-capability-class)を参照。
- **署名検証 (Signature Verification)** — artifactに対する署名を、信頼する鍵とpolicyに従って検証すること。pluginのdigestだけによるintegrity確認は、暗号署名の検証成功とは区別する。署名の成功とCapability・Sandboxの許可も別の条件である。[拡張プラグインの共通ランタイム契約 §4.1](../../../libraries/plugins/extension-plugin-runtime.md#41-integrity署名-policy)を参照。
- **拡張フック (Extension Hook)** — parserやruntimeへ、設定・登録情報・追加機能を接続する入口。`RunConfig.extensions` は設定の受渡しを担い、pluginの登録・検証の操作とは区別する。値を設定しただけで導入・実行許可が成立するとはみなさない。[std.parse §7.3](../../../libraries/std/parse/reference.md#73-標準拡張ネームスペース)と[§13](../../../libraries/std/parse/reference.md#13-stdparseplugin)を参照。
- **互換性検証 (Compatibility Verification)** — 対象どうしを組み合わせるために、必要なCapability、許容効果、カテゴリ、Stage等の条件を照合すること。DSL間の結果は `DslCompatibilityReport` で不足や差分を示す。pluginのartifact検証・導入判定とは適用先を分ける。[std.system §27](../../../libraries/std/system/reference.md#27-stdsystemruntime-dsl-capability-utility)と[拡張プラグインの共通ランタイム契約 §3](../../../libraries/plugins/extension-plugin-runtime.md#3-導入アクション契約)を参照。

<a name="標準ライブラリ支援モジュール"></a>

### CLI と開発支援 API

- **`reml`** — 利用者向けの実行・ビルド・検査等をまとめる公開CLI。各commandのstageと対応範囲は `reml commands inspect --output json` と[パッケージ管理と CLI](../../../tools/reml/reference/package-manager-cli.md)、実際の操作は[公開CLIガイド](../../guides/tooling/reml-cli-current.md)で確認する。
- **`remlc`** — コンパイル段階の開発・互換検証に使う内部ツールの名称。利用者向けCLIの正準名は `reml` である。責務の違いは[パッケージ管理と CLI](../../../tools/reml/reference/package-manager-cli.md)と[公開CLIガイド](../../guides/tooling/reml-cli-current.md)を参照。
- **`std.system.cli`** — 型付きデコーダーで CLI 引数を解析するモジュール。コマンドごとに得られる値の型を指定する。 [標準ライブラリ仕様](../../../libraries/std/system/reference.md#33-型付きcliと環境照会)
- **`std.tools.test`** — DSL向けのテストを支援する現行モジュール。assertion、snapshot/golden、fuzz、parser testを扱う。snapshotの既定動作は検証だけを行い、更新は明示した別経路で扱う。`std.testing` 等への論理的な移行先と、維持される現在の公開面を区別する。[std.tools §5](../../../libraries/std/tools/reference.md#5-stdtoolstest)を参照。
- **`std.text.pretty`** — `Doc` を合成し、指定幅に応じて改行や字下げを選んで文字列へ描画するモジュール。formatterやコード生成に使い、Unicodeの表示幅はtext/unicodeの契約に従う。[std.text §12](../../../libraries/std/text/reference.md#12-stdtextpretty)を参照。
- **`std.text.doc`** — ドキュメントコメントを文書モデルへ抽出し、Markdown/HTMLへ描画するモジュール。Doctestの結果モデルと失敗方針も扱い、実行ランナーの責務は `std.tools.test` と分担する。[std.text §13](../../../libraries/std/text/reference.md#13-stdtextdoc)を参照。
- **`std.tools.lsp`** — DSL向けのLSP位置・範囲・診断等の基本型とJSON-RPC helperを提供するモジュール。通常のLSP診断constructorと、公式parse packageから診断一覧を取り出す操作を同一視しない。[std.tools §6](../../../libraries/std/tools/reference.md#6-stdtoolslsp)を参照。

## 監査・移行関連

過去の移行や回帰検証の記録を読むための用語です。現在の利用方法は[公開 CLI ガイド](../../guides/tooling/reml-cli-current.md)、実装の入口は[Rust コンパイラ](../../../compiler/README.md)にあります。

- **Rust Frontend / `poc_frontend`** — `Rust Frontend` は `compiler/frontend` にあるRust版フロントエンドを指す。`poc_frontend` は移行期に使われた旧エントリ名である。現在の開発用バイナリは `reml_frontend` で、利用者向けCLIは `reml` である。[compilerの入口](../../../compiler/README.md)、Rust移行資産の説明、[公開CLIガイド](../../guides/tooling/reml-cli-current.md)を参照。
- **FFI/Core Prelude 回帰カテゴリー** — FFIとPreludeの連携を確認する回帰検証の分類名。Phase 4では `FFI-CORE-PRELUDE-001` 等の識別子で追跡した。過去の登録経緯はPhase 4の回帰是正計画で確認する。現在のPreludeとCapabilityの規則は[std.errors](../../../libraries/std/errors/reference.md)、[std.collections](../../../libraries/std/collections/reference.md)、[std.system](../../../libraries/std/system/reference.md)に従い、旧テスト名やshimの手順を現在の必須手順とはみなさない。
- **仕様整合性監査** — 仕様内外の用語・契約・リンク・例・Schema・実装証跡を照合する作業。観点は監査チェックリスト、過去の実施記録は2026年7月の監査計画を参照。監査の完了は、その対象・基準時点・検証範囲についての記録である。
- **`rust-gap` ラベル** — 仕様とRustフロントエンドの差分を移行期に追跡したラベル。差分の内容と実行証拠を対応付けて扱う。2025年の記録とclose状況は監査チェックリストの追跡表を参照し、ラベルの存在だけで現在も未対応とは判断しない。
