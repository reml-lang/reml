# Remlコンパイラ・ソースコード完全解説 V06――型表現・制約・推論

実装基準コミット: `5f53bde5d9cb774ca762f833b98cdfb6430807cf`

## 1. プログラムに書かれていない型を決める

V04でparserが組み立てたASTには、sourceに明記された型注釈だけが入っています。`let answer = 42`の`answer`が`Int`であることや、`let id = x => x`の引数と戻り値が同じ型であることは、ASTだけを眺めてもまだ確定していません。V06で読むtype checkerは、この「書かれていないが、式の使われ方から決められる型」をRustの値として表し、関係を集め、矛盾しない代入を作り、後段が利用できるtyped nodeへ固定します。

型推論を魔法の一語で済ませると、実装を直す時に入口が見えません。Reml frontendでは責務を少なくとも五つに分けています。`Type`が型そのものの構造を持ち、`Scheme`が多相的に再利用できる束縛を表し、`TypeEnv`が名前からschemeを引き、`Constraint`が二つの型の関係を記録し、`ConstraintSolver`が`Substitution`を更新します。巨大な`driver.rs`はこれらを式、pattern、関数、moduleのASTへ接続します。

```mermaid
flowchart LR
    A["parser AST"] --> D["TypecheckDriver"]
    E["TypeEnv: name → Scheme"] --> D
    D --> F["fresh TypeVariable"]
    D --> C["Constraint records"]
    C --> S["ConstraintSolver::unify"]
    S --> U["Substitution"]
    U --> T["typed draft finalization"]
    T --> R["TypecheckReport"]
    R --> M["metrics / telemetry / diagnostics"]
```

この図で特に注意したいのは、constraintからsolverへ伸びた矢印の意味です。一般的な教科書なら「制約列を生成し、最後にsolverへ渡して一括で解く」と説明できます。しかし現在の実装は、多くの地点で`Constraint::Equal`を記録した直後に`unify_with_span`を呼びます。`ConstraintSolver::solve`は渡された制約列を走査せず、その時点までに`unify`で蓄えたsubstitutionをcloneして返します。記録用のconstraint列と、実際の解決を進める操作は同じものではありません。

### 本巻を貫く小さなプログラム

以後は、概念をばらばらに暗記する代わりに次の形を何度も使います。

```reml
fn main() = {
    let id = x => x
    let one = id(1)
    let yes = id(true)
    (one, yes)
}
```

厳密なsurface構文の細部より、型状態の変化に注目します。lambdaへ入る時、引数`x`にはfreshな`'t0`が割り当てられます。本文も`x`なのでlambdaの型は`('t0) -> 't0`になります。束縛が汎化可能なら、環境に固定されていない`'t0`を量化し、概念上`forall 't0. ('t0) -> 't0`というschemeにします。`id(1)`を読む時は量化変数を新しい`'t1`へ置き換え、引数`Int`との等価制約から`'t1 := Int`を得ます。`id(true)`では同じschemeをもう一度instantiateして別の`'t2`を作り、`'t2 := Bool`を得ます。一度目の利用が二度目を`Int`へ固定しないことが、多相性の核心です。

この説明にはまだ省略があります。どの型がfreeなのか、環境にすでに現れる型変数を量化してよいのか、値でない式を無条件に汎化して安全か、`id`が未定義だった場合に処理をどう継続するか、型不一致をどのspanへ結び付けるかということです。後続の各節でsource symbolへ戻しながら穴を埋めます。

### ウォークスルー1――`1`だけなら何が起きるか

<!-- walkthrough -->

整数literalは、fresh variableを必要としない代表例です。driverのliteral分岐は`Int`に対応する`Type::Builtin(BuiltinType::Int)`を作り、typed expression draftへ載せます。制約もsubstitutionも増えないことがあります。それでもexpression counterやAST node counterは更新されます。型推論は、すべての式に型変数を割り当ててから解く処理ではありません。構文だけで型が決まる葉では具体型を直接返し、関係が必要な場所でだけfreshnessとunifyを使います。

## 2. 読解の座標系――型、関係、名前、確定値

sourceを読む前に、同じ`Type`値が置かれる場所によって意味を変えることを整理しましょう。`Type::Var('t0)`は未確定値であり得ます。`Constraint::Equal`のleft/rightに入れば解くべき関係の端点になります。`Scheme.ty`に入りquantifierへ登録されれば、利用ごとにfresh化される雛形になります。`Binding.scheme`に入れば名前解決の結果になります。typed draftに入れば、finalization時にsubstitutionを適用すべき暫定型になります。

これらは別々の型定義へ完全分離されていません。同じ`Type` enumを再利用するため、readerは「今どのphaseの値か」をcallerと所有者から判断する必要があります。Rustの型システムがphase distinctionをすべて保証してくれる設計ではありません。たとえばsubstitution適用前のdraftと適用後のtyped nodeを混ぜない責務はdriverのfinalization手順にあります。

### 四種類の「わからない」を分ける

型チェックを調べる時、次の四状態を`unknown`という一語に潰してはいけません。

1. fresh type variableは、これから制約で決まる正常な未知量である。
2. `BuiltinType::Unknown`はenumの具体的なsentinelであり、solverが任意の型へ自由に束縛する変数ではない。
3. unresolved identifierは名前解決の失敗であり、violationとmetricを生みつつ継続用のUnknown型を返す場合がある。
4. mismatchは二つの既知または部分的な型を一致させられなかったsolver errorである。

たとえば`missing + 1`で`missing`を見つけられなければ、driverは「未定義名」という問題を記録し、後続解析を続けるためUnknownを置きます。このUnknownとIntをunifyすれば、現在のsolverでは異なるBuiltin同士なのでmismatchになり得ます。最初の根本原因に加えて派生的な型エラーが生じる可能性を考える必要があります。fresh VarならIntへ束縛できるので挙動はまったく違います。

```mermaid
flowchart TD
    Q["型が未確定に見える"] --> V{"実体は何か"}
    V -->|"Type::Var"| F["正常な未知量; bind可能"]
    V -->|"Builtin Unknown"| S["継続用sentinel; concrete builtin"]
    V -->|"lookup失敗"| N["名前解決violation + fallback型"]
    V -->|"unify error"| X["Mismatch / Occurs / NotImplemented"]
```

### 情報の流れと観測の流れ

constraint列はsolverの入力であると同時に、reportとtelemetryの観測材料でもあります。metricsは`unify_calls`やconstraint種別を数えますが、型を解きません。telemetryはconstraintをnodeとedgeへ投影しますが、graph algorithmで追加解決をしません。diagnosticはsolver errorを読者向けの`TypecheckViolation`へ変えますが、errorから回復して正しい型を作るものではありません。

この区別はdebugの順序を決めます。最終型がおかしいなら、まずfresh variable、環境scheme、unify、substitution適用を見ます。graphだけがおかしいならtelemetry projectionを見ます。constraint countがおかしいならrecord箇所を見ます。表示messageがおかしいなら`unify_with_span`以降を見ます。同じreportに入るからといって同じ責務ではありません。

## 3. `TypeVariable`――未知量のidentity

<!-- book-anchor:typeck-type-representation -->

`TypeVariable`は`u32`の`id`をprivate fieldに持つ小さな値です。`Copy`、`Eq`、`Hash`をderiveするので、HashSetでfree variableを集めたり、IndexMapでsubstitutionのkeyにしたりできます。表示は`'t{id}`であり、ID 7なら`'t7`になります。このapostropheはsource language上の型変数名をそのまま保存したものではなく、推論内部の表示規約です。

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct TypeVariable {
    id: u32,
}

impl fmt::Display for TypeVariable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'t{}", self.id)
    }
}
```

identityは名前ではなく数値で決まります。二つの変数が両方`T`というsource annotationから生じたとしても、別のscopeや別のinstantiateでfreshに払い出されれば別IDになります。逆に同じIDを持つ値はcopyされても同じ未知量を指します。この性質が`('t0) -> 't0`のparameterとresultの同一性を表します。

### `TypeVarGen`の単調な払い出し

`TypeVarGen`は次のIDを示す`counter: u32`だけを持ちます。`next_type_var`は現在値から変数を作り、`wrapping_add(1)`でcounterを進めます。`fresh_type`はその結果を`Type::Var`へ包む便利関数です。default generatorの最初は`'t0`、次は`'t1`になります。

`wrapping_add`という選択は、overflow時にpanicせず0へ戻ることを意味します。通常のmoduleで2の32乗個のfresh variableを作ることは現実的ではありませんが、理論上は以前のIDと衝突します。sourceに「絶対にglobally unique」と書いてはいけません。実際の保証は、一つのgeneratorが現実的な解析範囲で順番に異なるIDを払い出す、という運用上のものです。

driverはmodule推論の中心で一つの`TypeVarGen`を作り、関数や式の`InferState`へmutable borrowで渡します。関数ごとに0へresetする設計ではないため、同じ推論run内ではtraceやdiagnosticに現れるIDを追いやすいです。一方、別runの`'t3`が同じ意味を持つとは限りません。IDは永続的なABIでもsource symbol IDでもありません。

### ウォークスルー2――lambdaのparameterとresult

<!-- walkthrough -->

`|x| x`にannotationがないとします。parameter処理はgeneratorから`'t0`を得て、local envへ`x : 't0`をbindします。bodyのidentifier lookupはそのschemeをinstantiateします。量化変数がないsimple schemeなら型はcloneされ、同じ`'t0`が返ります。driverはparameter列`['t0]`とbody result`'t0`から`Type::Arrow`を作ります。

ここでは「bodyを見た結果、戻り値が偶然同じ表示になった」のではありません。同じTypeVariable IDをschemeとidentifier lookupが保持したため、構造的に同一です。もしbodyが`1`ならresultはIntとなり、型は`('t0) -> Int`になります。もしbodyが別のunannotated lambdaならさらにfreshなIDが増え、nested Arrowになります。

### debug時にIDを読む

`'t12`が最終reportへ残った時、12という数自体からsource位置はわかりません。generatorはspan mapを持たないからです。発生地点を調べるには、traceを有効にする、constraint列でそのlabelを探す、式推論branchでfresh_typeが呼ばれる地点を追う、といった別の手掛かりが要ります。TypeVariableをsource locationと誤認すると、IDを安定化させるだけの無意味な修正へ向かいます。

## 4. `Type`――再帰する六つの形

`Type` enumはVar、Builtin、Arrow、App、Slice、Refの六variantからなります。`TypeKind`はpayloadを捨てた大分類で、`kind()`が一対一に返します。serializerは`kind` tagを使います。推論の中心は、これらを木として再帰的にたどることにあります。

```rust
pub enum Type {
    Var(TypeVariable),
    Builtin(BuiltinType),
    Arrow { parameters: Vec<Type>, result: Box<Type> },
    App { constructor: SmolStr, arguments: Vec<Type> },
    Slice { element: Box<Type> },
    Ref { target: Box<Type>, mutable: bool },
}
```

Arrowのparametersは複数引数を直接Vecで持ち、resultはBoxで再帰sizeを切ります。Appはconstructor名と0個以上のtype argumentsを持ちます。SliceとRefは専用variantで、いずれも内側をBoxにします。VarとBuiltinが葉になります。

```mermaid
flowchart TD
    T["Type"] --> V["Var('t0)"]
    T --> B["Builtin(Int)"]
    T --> A["Arrow"]
    A --> P1["parameter 0"]
    A --> PN["parameter n"]
    A --> R["result"]
    T --> AP["App constructor + arguments"]
    T --> SL["Slice element"]
    T --> RF["Ref target + mutable"]
```

### constructor関数は表現を統一する

`Type::var`、`builtin`、`arrow`、`app`、`slice`、`reference`は、callerがBoxやSmolStr変換を毎回書かずに済むようにします。特に`Type::app("List", args)`はconstructorを`Into<SmolStr>`で受けます。solverやsubstitutionも再構築時にこれらを使うため、所有権移動を簡潔に保てます。

constructor helperはsemantic validationをしません。Arrowのparameterが0個でも作れます。`Array`のargumentsが2個でもAppとして構築できます。RefのtargetがUnknownでも作れます。arityやconstructor存在性は別の場所で検査されます。データ型が表せる集合と、Reml sourceとして妥当な型の集合は同一ではありません。

### Var

Varはsolverが置換できる唯一の形です。Builtin Unknownを含む他のvariantは、内部にVarを含めることはあってもvariant自体がwildcardではありません。`Substitution`のkeyもType全体ではなくTypeVariableなので、`List<'t0>`を直接keyにすることはできません。代わりにapplyがAppのargumentsへ降り、内側の`'t0`を置換します。

### Builtin

BuiltinTypeはInt、UInt、Float、Bool、Char、Str、Bytes、Unit、Unknownの九種です。Displayはsourceやdiagnosticで読みやすい大文字名を返します。IntとUInt、StrとBytesは別variantであり、暗黙変換規則をBuiltin enumが持つわけではありません。unifyは同じBuiltin同士だけを成功させます。

### Arrow

Arrowはparameterの順序と数を保持します。unifyでは左右のarityが異なればただちにMismatchとし、同じであれば対応するparameterを先頭から再帰的にunifyし、最後にresultをunifyします。この順序のため、後半で失敗した場合でも、それより前のparameterのsubstitutionがsolverに残り得ます。unifyはtransactionではなく、失敗時に自動でrollbackしません。

### App

Appは`List<Int>`、`Option<'t0>`、`Result<T, E>`のようなnamed type constructor applicationを表します。constructorは単なるSmolStrです。unifyは名前とargument数の完全一致を要求し、その後argumentsを順にunifyします。alias展開はsolverではなくdriverの`unify_with_span`前段が担います。

### Slice

Sliceは表示上`[T]`となる専用variantです。Appの`Slice<T>`とはRust enum上は別物です。solverには`Array<T>` AppとSlice variantを互換にする特例がありますが、`Slice<T>` Appとの互換特例はありません。iterator helperはSlice variant、Array App、Slice Appの三つをiterator sourceとして認識します。componentごとの表現差を読まないと、「iteratorでは通るのにunifyでは同じ扱いにならない」という現象を見落とします。

### Ref

Refはtargetとmutable flagを持ちます。Displayはimmutableを`&T`、mutableを`&write T`とします。unifyはmutabilityが一致しなければtargetを見る前にMismatchにし、一致すればtargetへ降ります。現在のsolverにはsubtypingやmutableからimmutableへのcoercionはありません。

### ウォークスルー3――複合型を木として読む

<!-- walkthrough -->

`(&write Array<'t0>, Bool) -> Result<[Int], 't1>`に相当する内部型を考えます。rootはArrow、parametersは二つです。第一parameterはmutable Refで、そのtargetはApp Array、さらにそのargumentがVar`'t0`です。第二parameterはBuiltin Boolです。resultはApp Resultで、第一argumentはSlice Int、第二argumentはVar`'t1`です。

substitutionが`'t0 := Str`、`'t1 := Unit`なら、applyはArrowからparameters/resultへ、Refからtargetへ、Appからargumentsへ、Sliceからelementへ再帰します。結果は`(&write Array<Str>, Bool) -> Result<[Int], Unit>`となります。新variantを追加する時にapply、free variable収集、contains、Display、kind、unifyのどれか一つでも分岐を落とすと、木の一部だけが古い状態で残ります。

## 5. 表示文字列は便利だが型identityではない

`Type::label()`は現在`to_string()`をそのまま返します。telemetryのconstraint graphはこのlabelをnode keyの一部に使います。diagnosticも型を文字列化します。したがってDisplayは単なるdebug decoration以上の影響を持ちます。しかしsolverの等価性はDisplayではなく、deriveされた構造的`PartialEq/Eq`とmatch branchで決まります。

由来は異なるのに同じ表示になり得る表現や、表示は異なるのに特例でunifyできる表現があります。たとえばSlice variantの`[Int]`とArray Appの`Array<Int>`は表示が異なりますが、solverの特例で一致します。一方、constructor名が同じでもargumentsの数が違えばApp同士はMismatchになります。graph node dedupはlabelベースなので、型identityの完全なinterning tableではありません。

### `Unknown`はtop typeでもwildcardでもない

Builtin UnknownはDisplayも`Unknown`で、他のBuiltinと同じenum branchに入ります。unifyのBuiltin成功条件は`left_builtin == right_builtin`であるため、UnknownとUnknownは成功し、UnknownとIntは失敗します。言語理論上の「任意の型を受け入れるtop」や、parser patternのwildcardとは異なります。

未解決identifierに対してUnknownを返す目的は、typed treeを欠損させず後続処理を継続することにあります。Unknownは万能にunifyできないため、後段で追加のmismatchを生むことがあります。この診断cascadeを抑えるpolicyを導入するなら、Builtin enumだけでなくsolver、driver recovery、violation dedup、testを同時に考える必要があります。

### ウォークスルー4――Unknownとfresh Var

<!-- walkthrough -->

左辺を`'t0`、右辺をIntとしてunifyすれば、Var branchが`bind_variable('t0, Int)`を呼び、substitutionにentryが入ります。左辺をUnknown、右辺をIntにすると、どちらもBuiltinであるものの値が異なるためguardを通らず、最後のMismatchに落ちます。画面上ではどちらも「まだ型がわからない」ように見えても、solverの操作可能性が異なります。

この差はextension実装で重要です。新しいexpression branchで本来fresh_typeを返すべきところにUnknownを置くと、周囲の情報から型が決まらなくなります。逆に名前解決の失敗に対してfresh Varを置くと、後続の利用から一見もっともらしい型が付き、根本の未定義名を見逃しやすくなります。fallbackの選択は意味を持ちます。

## 6. 自由型変数――汎化してよい未知量を探す

`Type::free_type_variables`はHashSetを作り、privateな`collect_free_type_variables`で木を再帰的にたどります。VarならIDをinsertし、Arrowなら全parameterとresult、Appなら全argument、Sliceならelement、Refならtargetをたどります。Builtinには何もしません。

ここでいうfreeは、Type単体の構造内にbinderがないため、出現するVarをすべて集めるという意味です。Schemeのquantifierを差し引く処理はこのmethodにはありません。`Scheme.ty.free_type_variables()`を呼べば、量化済み変数も集合に入ります。callerがschemeの文脈を踏まえて扱う必要があります。

```mermaid
flowchart TD
    TY["('t0, List<'t1>) -> 't0"] --> P0["'t0"]
    TY --> P1["List<'t1>"]
    P1 --> V1["'t1"]
    TY --> R0["'t0"]
    P0 --> SET["HashSet {'t0, 't1}"]
    V1 --> SET
    R0 --> SET
```

同じ`'t0`がparameterとresultに二度現れても、HashSetなので一件になります。順序は保証されません。driverの`generalize_type`は差集合をVecに変換した後、IDでsortして安定したquantifier順にします。serializationやtestがHashSet iteration orderに依存しないための小さいが重要な処理です。

### `contains_variable`とoccurs relation

`contains_variable`も同じType treeを再帰的にたどりますが、特定のIDが一つでもあればtrueを返します。solverのoccurs checkは、`'t0`をある型へbindする前にその型が`'t0`を含むか調べます。free variable収集が「集合を作る」操作、containsが「一つの存在を短絡評価する」操作です。

新しいType variantを追加する時、この二つのmethodは同時に更新する必要があります。containsの更新だけ落とせば無限型を通す危険があり、free variable収集の更新だけ落とせば必要な量化が行われません。compiler sourceの完全解説として大切なのは、enum variant一覧よりこの保守上の対称性です。

### 環境の自由型変数

`TypeEnv::free_type_variables`はcurrent scopeの各Bindingについて`scheme.ty`と`scheme.constraints`内のTypeから自由型変数を集め、parentへ再帰します。現実装はscheme.quantifiersを集合から差し引きません。つまり量化済み変数も環境側のfree setに入り得ます。driverは`ty.free_type_variables() - env.free_type_variables()`で一般化候補を求めるため、この実装詳細は一般化の広さに影響します。

理論上のHindley–Milnerでいう`FV(Γ)`は各schemeのfree variables、すなわちschemeで量化された変数を除いた集合です。Remlのmethod名から教科書どおりの計算を推測せず、実装が何を収集するかを読む必要があります。本巻では理想式とcurrent truthを並べますが、current sourceの挙動を優先して記述します。

### ウォークスルー5――環境に捕まっている変数

<!-- walkthrough -->

推論中のenvに`cell : 't0`というsimple schemeがあり、新しい式の型が`('t0) -> 't1`だったとします。型側のfree setは`{'t0,'t1}`、環境側には`'t0`があります。差集合は`'t1`だけなので、`'t0`を量化してはいけません。新しい束縛は外側のcellと同じ未知量を共有し続ける必要があるからです。

もし両方を量化すると、利用ごとのinstantiateで`'t0`まで別物になり、outer environmentとの関係が失われます。free variable差集合は抽象的な集合演算ではなく、lexical contextとの接続を保つ安全装置です。

## 7. `Scheme`――一つの型を何度もfreshに使う

<!-- book-anchor:typeck-scheme-contract -->

`Scheme`は`quantifiers: Vec<TypeVariable>`、`constraints: IndexMap<ConstraintName, Type>`、`ty: Type`を公開fieldとして持ちます。`ty`が本体、quantifiersが利用ごとにfresh化すべき変数、constraintsが名前付き付帯条件です。公開fieldなので、driverはconstructorの呼び出し後にquantifierを設定できます。

```rust
pub struct Scheme {
    pub quantifiers: Vec<TypeVariable>,
    pub constraints: IndexMap<ConstraintName, Type>,
    pub ty: Type,
}
```

`Scheme::simple(ty)`はquantifierとconstraintsを空にします。monomorphicな束縛や汎化しないvalue restriction経路で使われます。`with_constraint`はbuilder styleで名前とTypeをIndexMapへ追加します。同名ならIndexMapの値が置換されます。

### `Scheme::generalize`という名前の注意

current sourceの`Scheme::generalize(ty)`はfree variablesを計算しません。`simple`と同じくquantifiersとconstraintsを空にしてTypeを保存するだけです。doc commentにも「現状は単純化」と明記されています。driverでの実際の汎化は別の`generalize_type(env, ty)` helperが担当し、候補を計算してから`Scheme::generalize`を呼び、返されたschemeのquantifiersに代入します。

```rust
pub fn generalize(ty: Type) -> Self {
    Self {
        quantifiers: Vec::new(),
        constraints: IndexMap::new(),
        ty,
    }
}
```

API名だけを読んで`Scheme::generalize(Type::var(t0))`がforallを作ると期待すると誤ります。unit doc exampleもquantifiersが空であることを確認しています。将来method側へ計算を移すならenvが必要になるか、量化候補を引数で受ける必要があります。callerとの責務境界を同時に変更しなければなりません。

### driverの`generalize_type`

driver helperはまずTypeのfree setを取り、envのfree setに含まれないものだけを残します。それをVecに集めて`id()`でsortし、quantifiersが空のschemeを作ってからそのVecを設定します。この二段階がcurrent truthです。

```mermaid
flowchart LR
    T["FV(type)"] --> DIFF["minus FV(env)"]
    E["FV(env)"] --> DIFF
    DIFF --> V["Vec + sort by id"]
    V --> G["Scheme::generalize(type)"]
    G --> Q["scheme.quantifiers = Vec"]
```

constraints fieldに入ったTypeの変数を量化候補へ含める処理は、このhelperのType入力だけからは行われません。制約付き多相を拡張する時は、scheme.constraints内のfree variablesとquantifierの整合を明示的に設計する必要があります。

### instantiate

`instantiate`はquantifiersが空なら`ty.clone()`を返します。空でなければ空のSubstitutionを作り、各quantifierをgeneratorの新しいTypeVarに対応付け、scheme.tyへapplyします。元のquantifier IDを再利用せず、呼び出しのたびにfresh variableを作ります。

constraints fieldにはこのsubstitutionを適用しません。返り値もTypeだけで、instantiateされたconstraint列を返しません。したがってcurrent APIの多相利用で直接具体化されるのは本体Typeです。制約付きschemeを本格的に解く場合、この戻り値設計は見直し候補になります。

### ウォークスルー6――identityを二回instantiateする

<!-- walkthrough -->

schemeがquantifiers=`['t0]`、ty=`('t0) -> 't0`だとします。generatorの次のIDが10なら、一回目のinstantiateはlocal substitution`'t0 → 't10`を作り、`('t10) -> 't10`を返します。scheme本体は変化しません。二回目は`'t11`を払い出し、`('t11) -> 't11`を返します。

一回目のcallで`'t10 := Int`となっても、二回目の`'t11`には影響しません。solverのglobal substitutionには`'t10`のentryが入るものの、schemeに保存された`'t0`を直接書き換えていないからです。このfresheningがなければ、idは最初の利用型へ固定されます。

### ウォークスルー7――量化なしscheme

<!-- walkthrough -->

mutableまたはexpansiveなbindingが`'t20`を含む型をsimple schemeで環境へ入れたとします。lookupのたびにinstantiateはcloneを返し、同じID`'t20`を保持します。最初の利用でIntへbindされれば次の利用にも同じsolver substitutionが適用されます。これは多相的なfresheningをしないmonomorphic共有であり、value restrictionの実装効果です。

### 現行補足――RPB4I追補: 明示generic scopeとtrait obligation {#rpb4i-v06-generic-obligation}

明示type parameterはparameter、return annotation、`where`節で同じgeneric scopeへ解決します。`fn keep<T>(value: T) -> T`では、scalarだけでなくrecord、sum、nested payloadや戻り値へ現れないphantom parameterも回帰で固定しています。戻り値annotationだけが別のfresh variableへ分離されると、callごとの具体化やbranch conflictの因果が崩れるためです。

`where T: Label`は表示用metadataではなくtrait obligationを作ります。callerで具体型が決まると、その型に対するimpl identityを選び、dictionary parameterとしてgeneric calleeへ渡します。同じtraitを二つのtarget型へ要求する場合もtargetを含む別identityとして保持します。aliasはtransparentに正規化し、newtypeはnominalに区別します。注釈なしrecord literalからのidentity確定はまだ広げず、未確定型を任意implへ落としません。

## 8. `Substitution`――未知量から型への現在の答え

<!-- book-anchor:typeck-constraint-unification -->

Substitutionは`IndexMap<TypeVariable, Type>`をprivate fieldに持ちます。`insert`、`get`、`apply`、`apply_unwrap`、`merge`が公開されています。IndexMapなので挿入順を保ちますが、意味上の優先順位はkey lookupで決まります。同じvariableをinsertすれば後のTypeで上書きします。

substitutionは「型を書き換えたAST」ではなく、未知量と現在判明した型の対応表です。solverはこの表をmutable stateとして持ち、unifyの冒頭で左右へ適用します。typed draftは最後に表を使って確定型へ変換されます。

### `apply`の再帰

Varならmapをlookupし、見つかったTypeへ再帰的に`apply`します。Builtinはcloneということです。Arrow、App、Slice、Refは子へ再帰しconstructor helperで組み直します。visited集合で同じTypeVariableへの再訪を止めるため、破損したcycleでも無限再帰しません。

```rust
pub fn apply(&self, ty: &Type) -> Type {
    match ty {
        Type::Var(variable) => self.get(variable).cloned().unwrap_or(Type::Var(*variable)),
        Type::Builtin(_) => ty.clone(),
        Type::Arrow { parameters, result } => {
            let parameters = parameters.iter().map(|p| self.apply(p)).collect();
            Type::arrow(parameters, self.apply(result))
        }
        Type::App { constructor, arguments } => {
            Type::app(constructor.clone(), arguments.iter().map(|a| self.apply(a)).collect())
        }
        Type::Slice { element } => Type::slice(self.apply(element)),
        Type::Ref { target, mutable } => Type::reference(self.apply(target), *mutable),
    }
}
```

mapに`'t0 → 't1`、`'t1 → Int`がある時、`apply('t0)`はIntまで推移的に追います。`apply(List<'t0>)`も`List<Int>`になります。この固定点解決により、具体化済みList/Map束縛の制約が後続呼出しで別型へ上書きされる経路を閉じています。

### mergeはcompositionではない

`merge(other)`はotherのentriesを順にselfへinsertします。同keyはotherが勝ちます。既存entryの右辺へother substitutionを適用したり、otherの右辺へselfを適用したりしません。数学的な代入合成ではなく、mapの上書きmergeです。

この違いはscheme instantiateのlocal substitutionでは問題になりにくいです。quantifierごとにfresh Varを直接割り当て、互いに参照しないからです。しかし将来複数solverの結果をmergeするなら、chainの正規化とoccurs関係を別に扱う必要があります。

```mermaid
flowchart TD
    IN["Type input"] --> K{"variant"}
    K -->|Var| L["one map lookup"]
    K -->|Builtin| C["clone"]
    K -->|Arrow| AR["apply params + result"]
    K -->|App| AP["apply arguments"]
    K -->|Slice| SL["apply element"]
    K -->|Ref| RF["apply target; keep mutable"]
```

### ウォークスルー8――推移的なVar置換

<!-- walkthrough -->

substitution Sを`{'t0 → 't1, 't1 → Int}`とします。S.apply(`'t0`)は一回でIntになります。S.apply(`('t0) -> 't1`)も`(Int) -> Int`となります。visited集合は枝ごとに管理され、正しい共有をcycleと誤認しません。

この非対称はtree位置の違いではなくmap chainの長さによります。final typed outputへ未解決Varが残った時は、「制約が足りない」だけでなく「代入がchainで、適用回数が一度だった」可能性も調べます。修正するならapplyを再帰化した時のcycle安全性を同時に考えます。

### ウォークスルー9――複合型への適用

<!-- walkthrough -->

S=`{'t0 → Str, 't1 → Bool}`を`(&'t0) -> Option<'t1>`へ適用します。Arrowがparameterとresultを訪れ、Refがtargetの`'t0`をStrへ置換しmutable=falseを保持します。Appがconstructor Optionを保持し、argumentの`'t1`をBoolへ置換します。結果は`(&Str) -> Option<Bool>`です。

このwalkthroughは新variant実装のreview checklistにもなります。型のsemantic fieldには再帰適用し、constructor名やmutabilityのような非型fieldはそのまま保存します。

### 現行補足――2026-08-23追補――具体化済みコレクション束縛

`Substitution::apply`はVar chainをvisited集合付きで推移的に解決します。`a → b`、`b → Int`なら一回でIntへ到達し、`List<a>`も`List<Int>`になります。これにより、空List/Mapを最初の操作で具体化した束縛を、後続呼出しが異なる要素型・キー型へ再束縛する経路を拒否します。各式で独立に生成する空コレクションの多相性と、具体化済み束縛の単相性を混同しません。

## 9. `Constraint`――解く関係と記録する関係

Constraint enumはEqual、HasCapability、ImplBoundの三種を持ちます。Equalはleft/right Type、HasCapabilityはType・capability label・CapabilityContext、ImplBoundはTypeとimplementation labelを持ちます。それぞれconstructor helperがあります。

Equalはcore solverが実際にunifyできる関係です。HasCapabilityとImplBoundはtelemetry graphや後続policyの材料になりますが、`ConstraintSolver::solve`がvariantをmatchして処理する実装はありません。`solve`の引数名は`_constraints`で、現在は無視されます。

```rust
pub fn solve(
    &self,
    _constraints: &[Constraint],
) -> Result<Substitution, ConstraintSolverError> {
    Ok(self.substitution.clone())
}
```

したがってconstraint列へEqualをpushしただけではsubstitutionは更新されません。driverが同じ地点で`unify_with_span`を呼ぶことが必要です。新しいexpression branchを実装し、観測用constraintだけ追加してunifyを忘れると、telemetryにはedgeが見えるのに型は解けません。逆にunifyだけ呼びconstraintをrecordし忘れると型は正しくてもmetricsやgraphが欠けます。

### 三つのconstructor

`Constraint::equal(left, right)`はcontextなしの純粋な等価関係を作ります。`has_capability(ty, label)`はCapabilityContext::default、すなわちstageがstableでrequirementsが空のcontextを入れます。特別なstage contextが必要ならvariantを直接構築するか別経路で設定する必要があります。`impl_bound`はimplementation名をSmolStrへ変換します。

constraint自体はSpanを持ちません。型不一致をsource locationへ戻す情報は、driverがunify呼び出し時に別引数として持ちます。telemetry graphのedgeにもspanはありません。constraintを単独でexportした時、どのsource expressionが生成したかを完全には復元できません。

### ウォークスルー10――記録だけでは解けない

<!-- walkthrough -->

空solverとconstraints Vecを用意し、`Equal('t0, Int)`をVecへpushします。ここでsolver.substitutionは空のままです。`solver.solve(&constraints)`を呼んでも空のcloneが返ります。次に`solver.unify('t0, Int)`を明示的に呼ぶとentryが入り、solveはそのentryを返します。

この挙動は「未完成だから無視してよい細部」ではありません。current sourceをdebugする上での契約です。将来solveがconstraint列を走査するようになった時は、driverの即時unifyと二重適用しない設計変更が必要になります。

### observabilityとしてのconstraint

telemetryはEqualの左右をtype nodeにし、異なるnode IDならEqual edgeを張ります。HasCapabilityはtypeからcapability node、ImplBoundはtypeからimplementation nodeへedgeを張ります。constraint列は解法の完全なtraceではなく、登録された関係のsnapshotです。unify内部で再帰的に生じたparameter単位の比較がすべて別Constraintとして追加されるとは限りません。

## 10. `unify`――二つの型を同じにする分岐

`ConstraintSolver::unify(left, right)`は、まず現在のsubstitutionを左右へ一度適用し、その結果をmatchします。順序はVar、Builtin、Arrow、App、Array/Slice特例、Slice、Ref、fallback mismatchです。左右対称に見える操作ですが、patternの順序とsubstitution mutationの時点を読む必要があります。

```mermaid
flowchart TD
    U["unify(left, right)"] --> A["apply current substitution"]
    A --> V{"either side Var?"}
    V -->|yes| BV["bind_variable"]
    V -->|no| B{"same Builtin?"}
    B -->|yes| OK["Ok"]
    B -->|no| AR{"both Arrow?"}
    AR -->|yes| UA["arity check; params; result"]
    AR -->|no| AP{"both App?"}
    AP -->|yes| UC["constructor/arity; args"]
    AP -->|no| AS{"Array App ↔ Slice?"}
    AS -->|yes| UE["unify element"]
    AS -->|no| SS{"both Slice?"}
    SS -->|yes| UE
    SS -->|no| RR{"both Ref?"}
    RR -->|yes| MR["mutability; target"]
    RR -->|no| MM["Mismatch"]
```

### Var branch

leftがVarならrightを、そうでなくrightがVarならleftを`bind_variable`へ渡します。両方Varでも最初のbranchに入り、left variableをright Varへbindします。ただし同じIDならplaceholder equalityでno-opになります。異なるIDなら一方向のentryが入ります。

### Builtin branch

両方Builtinかつenum値が同じ時だけOkになります。違うBuiltinは専用error branchを持たず、最後のMismatchへ進みます。数値promotionやUnknown wildcardはありません。

### Arrow branch

双方がArrowならarityを比較します。異なれば、分解したpartsから左右のArrowを再構築してMismatchへ入れます。同じならzipでparameterを順にunifyし、一つでも失敗すれば`?`で直ちに返します。すべてのparameterが成功した後にresultをunifyします。

途中まで入ったsubstitutionは失敗時にも残ります。たとえば`('t0, Bool)->Unit`と`(Int, Str)->Unit`を比較すると、第一parameterで`'t0 := Int`が入り、第二でBool/Str mismatchになります。callerがerror後も同じsolverを使うなら、このpartial mutationを前提にしなければなりません。

### App branch

constructor名またはarguments長が異なればMismatchになります。両方一致すればargumentsを順にunifyします。nominalな名前一致が先で、構造が同じ別名constructorを自動では一致させません。aliasはdriverが事前に展開します。

### SliceとRef

Slice同士はelementをunifyします。Ref同士はmutable flagを先に比較し、異なれば元のRef構造でMismatch、一致すればtargetをunifyします。Refとtargetそのもの、Sliceとelementそのものをcoerceするbranchはありません。

### ウォークスルー11――関数型の単一化

<!-- walkthrough -->

左を`(Int) -> Bool`、右を`('t0) -> 't1`とします。冒頭のapplyではまだ変化はありません。Arrowのarityはどちらも1です。parameterの`unify(Int, 't0)`はright Var branchから`'t0 := Int`を入れます。resultの`unify(Bool, 't1)`は`'t1 := Bool`を入れます。最終的なsubstitutionは2つのentryです。

逆順に渡すと最初のVar branchの向きは変わり得ますが、具体型との比較なら同じ対応を得ます。Var同士の場合は方向がmapのchain形状へ影響します。型の意味が同じでも内部substitutionの正規形が一意とは限りません。

### ウォークスルー12――arity mismatchとpartial state

<!-- walkthrough -->

`(Int) -> Bool`と`(Int, Str) -> Bool`はparameter数が1対2なので、parameter内部を一つもunifyせずMismatchになります。一方`('t0, Bool) -> Unit`と`(Int, Str) -> Unit`はarityが同じなので、`'t0 := Int`を追加してから第二parameterで失敗します。どちらも最終結果はerrorですが、solver stateは異なります。

error recovery後の型表示が予想外なら、失敗したunifyがatomicだったと仮定せずsubstitutionを確認します。transactionalにしたいならcloneして成功時だけcommitするなどの設計が必要ですが、current implementationはそうなっていません。

## 11. occurs check――無限に自分を含む型を拒む

`bind_variable`は三段階です。対象のTypeが同じVarならOkです。TypeがvariableをcontainsするならOccurs errorです。それ以外ならsubstitutionへinsertします。

```rust
fn bind_variable(&mut self, variable: TypeVariable, ty: Type)
    -> Result<(), ConstraintSolverError>
{
    let placeholder = Type::Var(variable);
    if ty == placeholder { return Ok(()); }
    if ty.contains_variable(&variable) {
        return Err(ConstraintSolverError::Occurs(variable, ty));
    }
    self.substitution.insert(variable, ty);
    Ok(())
}
```

`'t0 = List<'t0>`を許すと、代入を展開するたびに`List<List<...>>`となり有限のType treeで表せません。occurs checkはこの循環をbind前に止めます。Arrow、App、Slice、Refのすべてへcontainsが降りるため、直接のListだけでなく`('t0)->Int`や`&'t0`も拒みます。

```mermaid
flowchart LR
    V["'t0"] --> EQ["="]
    EQ --> L["List<'t0>"]
    L --> V
```

### ウォークスルー13――self applicationの形

<!-- walkthrough -->

untyped lambda calculusの`|x| x(x)`を単純化して考えます。xの型を`'t0`、call resultを`'t1`とすると、calleeであるxには`('t0) -> 't1`のような関数型であることが要求されます。つまり`'t0`と`('t0)->'t1`をunifyしようとします。bind前のcontainsがparameter内の`'t0`を見つけ、Occursを返します。

driverの`unify_with_span`はOccursをtype mismatch violationへ変換し、noteでoccurs由来を補います。solver error enumをそのまま利用者へserializeするのではありません。source spanと読者向けmessageの責務はdriver側にあります。

### indirect cycleへの注意

current contains checkは、unify冒頭でbindしようとするTypeへ現在のsubstitutionを推移的に適用した後に行われます。長いchainも終端まで解決しますが、任意の外部生成mapが完全にacyclicだとは断言せず、visited guardを防御として残します。

特に`Substitution::merge`はoccurs checkを通さずentryを上書きできます。外部で構築したIndexMapから`From`でも作れます。ConstraintSolverの通常unify経路と、Substitution API全体の保証範囲を分けて読む必要があります。

## 12. ArrayとSlice――一つだけ置かれた互換橋

solverには、`Type::App { constructor: "Array", arguments: [T] }`と`Type::Slice { element: U }`を左右どちらの順でも認識し、TとUをunifyする特例があります。constructorがArrayでargument数が1というguardを満たす時だけです。

このbranchはApp同士の一般branchより後にあります。したがってArray App同士なら通常のApp branchでconstructor/arityを確認しargumentsをunifyします。Array App対Slice variantの時だけ特例へ入ります。`Type::App("Slice", [T])`対Slice variantは特例に一致せずMismatchになります。

### ウォークスルー14――`Array<Int>`対`[Int]`

<!-- walkthrough -->

leftがArray App、rightがSlice variantなら、guardがconstructorとarityを確認します。argumentsから唯一のIntをpopし、SliceのBoxからIntを取り出して再帰unifyします。同じBuiltinなので成功します。Array/StrとSlice/Intならelement比較でMismatchになります。

Array argumentsが0または2ならguardに入らず、最後のMismatchへ落ちます。`expect("Array expects 1 type argument")`はguard成立後なので通常到達ではpanicしません。arity検査とpopの関係もsourceで確認できます。

### 表現正規化ではない

成功してもArrayをSliceへ書き換えるsubstitutionは入りません。両辺にVarがなければsolver stateは変わらずOkを返します。したがって「unifyに成功したから最終Typeが一つのcanonical representationになる」とは限りません。callerが元のTypeを保持していればArrayとSliceは別表示のまま残ります。

この点はtyped draft finalizationで重要です。substitutionはTypeVariableだけをkeyにするので、concrete Array/Sliceのvariant差を消せません。canonicalizationが必要なら別passまたはconstructor変換が要ります。

## 13. iterator専用lane――型から辞書情報とstage snapshotへ

<!-- book-anchor:typeck-iterator-constraint -->

`constraint/iterator.rs`の`solve_iterator`はConstraintSolverとは別のspecialized resolverです。入力Typeをpattern matchし、対応するcollection形なら`IteratorDictInfo`を返します。名前にsolveと付きますが、substitutionを更新せず、Constraint列も受け取りません。

認識する形は次のとおりです。

- Slice variant、Array<T> App、Slice<T> AppはArrayLike。
- Iter<T>とIteratorState<T>はBuiltinIter。
- Option<T>はOptionLike。
- Result<T, ...>はResultLikeで、先頭argumentをelementとする。
- それ以外、または必要arityを満たさない形はNone。

Resultだけはargumentsが空でなければよく、error typeなど後続argumentsの個数を固定しません。elementは常にarguments[0]です。custom iterator constructorを自動で`IteratorKind::Custom`にするfallbackはありません。Custom variantはprofile表現として存在しますが、solve_iteratorのdefault branchはNoneを返します。

### `IteratorDictInfo`

dict infoはsource_type、element_type、kind、stage_profileを所有します。`new`がkindからprofileを作ります。sourceとelementをcloneするため、元Typeへの参照寿命に依存しません。これは実行時辞書そのものというより、型チェック中に解決したiterator分類と監査情報です。

```mermaid
flowchart TD
    S["source Type"] --> M{"solve_iterator"}
    M -->|"[T] / Array<T> / Slice<T>"| A["ArrayLike; element T"]
    M -->|"Iter<T> / IteratorState<T>"| B["BuiltinIter; element T"]
    M -->|"Option<T>"| O["OptionLike; element T"]
    M -->|"Result<T,...>"| R["ResultLike; element T"]
    M -->|other| N["None"]
    A --> P["IteratorStageProfile"]
    B --> P
    O --> P
    R --> P
```

### stage profile

ArrayLikeはrequiredがExact(stable)、actualもstable、capability labelは`iter.array`です。BuiltinIter、OptionLike、ResultLikeはrequiredがAtLeast(beta)、actualがbetaで、それぞれ`iter.builtin`、`iter.option`、`iter.result`を持ちます。Custom(label)はrequiredがAtLeast(beta)、actualがlabelから作ったStageId、capabilityはNoneになります。

ここではstageの全面的な意味論には踏み込みません。V06で重要なのは、iterator型解決がelement Typeだけでなくstage/capabilityの観測値も同時に作るという境界です。実際のstage policyとviolation生成はV07で詳しく読みます。

### snapshot

`stage_snapshot`はprofileを`IteratorStageSnapshot`へ変え、source Typeの`label()`もStringで保存します。snapshotにはrequired、actual、optional capability、kind label、source labelが入ります。後からType treeを再解析せずdiagnosticやauditへ出せる形です。

ArrayLikeのkind labelは`array_like`、Customは`custom:{label}`になります。sourceは表示文字列なので、構造化Typeを保存するfieldではありません。Display変更がtelemetry snapshotへ波及します。

### ウォークスルー15――`Result<Int, E>`をiteratorとして解く

<!-- walkthrough -->

source TypeがApp Result、argumentsが[Int, E]なら、non-empty guardを通り、elementはInt、kindはResultLikeになります。profileはrequiredがAtLeast(beta)、actualがbeta、capabilityが`iter.result`です。snapshot sourceは`Result<Int, E>`というlabelになります。

error側Eはelementとして採用されず、solverで解かれもしません。solve_iteratorはResultのsemantic validityやEの型を検査する関数ではなく、iterator viewの先頭要素だけを抽出するspecialized laneだからです。

### ウォークスルー16――同じSlice名の三表現

<!-- walkthrough -->

Slice variant`[Int]`、Array App`Array<Int>`、Slice App`Slice<Int>`はいずれもsolve_iteratorでArrayLikeになります。一方、core unifyでSlice variantとの互換特例があるのはArray Appだけで、Slice Appではありません。二つのmoduleが持つmatch表は目的が違います。

新しいcollection typeをiterator対応にするとき、solve_iteratorへbranchを足すだけでよく、core unify互換まで必要とは限りません。逆に表現aliasとしてunifyできても、iterator semanticsを持つとは限りません。変更理由を「型等価性」と「iteration capability」に分解します。

### 現行補足――Cycle 4追補: dictionary tag生成も型情報のconsumerである {#cycle4-v06-dictionary-tag}

多相なtrait callを辞書渡しへ下げるとき、type inferenceの結果は単なる表示labelではなくdispatch selectorの入力になります。旧`dict_param_tag`はargument型が欠落した場合や、候補implの対象型と一致しない場合に0を返していました。0は「不明」を表す予約値ではなく先頭implの正規tagなので、型情報不足が任意の正常実装へ化けます。

現行helperは`Option<i64>`を返します。`None`はargument欠落・型不一致を保持し、callerは有効候補と一致しないsentinelへ投影します。重要なのはsentinelの数値そのものではなく、正常tag空間へ入らないことです。型推論の回復値や`Unknown`をexecution semanticsへ昇格させないという、本巻のreport validityと同じ原則がdictionaryにも適用されています。

impl identityも`split("::").nth(1)`ではなく、完全なtrait prefixを除きます。namespaceを含む`pkg::Show::Int`に対して、trait名`pkg::Show`をownerとして`Int`だけを得ます。別namespaceの似た文字列は候補になりません。型labelの正規化は`Int`と`i64`の既存対応を維持しますが、identityの所有者確認と表示上の型正規化を別段階で読む必要があります。

## 14. `TypeEnv`――名前を型スキームへ結ぶlexical chain

<!-- book-anchor:typeck-environment-contract -->

式中のidentifierを型へ変えるには、sourceの名前を推論値へ対応付ける環境が要ります。`TypeEnv`は単一のHashMapではなく、値束縛、stdlib surface metadata、import情報、型宣言、型constructor、それぞれのmetadata、parentをまとめた構造です。値の名前解決だけを見ても`bindings`と`parent`、sourceからの可視性まで見るならsurfaceとimportsも関係します。

```rust
pub struct TypeEnv {
    bindings: IndexMap<String, Binding>,
    binding_surfaces: IndexMap<String, SurfaceMetadata>,
    imported_names: HashSet<String>,
    imported_namespace_aliases: HashSet<String>,
    imported_namespace_targets: IndexMap<String, String>,
    type_decls: IndexMap<String, TypeDeclBinding>,
    type_decl_surfaces: IndexMap<String, SurfaceMetadata>,
    type_constructors: IndexMap<String, TypeConstructorBinding>,
    type_constructor_surfaces: IndexMap<String, SurfaceMetadata>,
    parent: Option<Box<TypeEnv>>,
}
```

IndexMapの採用は、同名keyの置換と安定した登録順を両立します。lookupのsemanticはcurrent scope優先です。current bindingsにnameがあればそのBindingを返し、なければparentへ再帰します。この単純なshadowing規則がlambda parameter、block local、match arm bindingを外側の名前より優先させます。

### `Binding`はSchemeだけではない

Bindingはscheme、mutable、importedの三fieldを持ちます。`Binding::new`はmutable/importedをfalseにし、`with_flags`が明示値を受けます。TypeEnvの`insert`はnew、`insert_with_flags`はwith_flagsを使います。assignment validationやsurface resolutionでは型本体だけでなくflagも意味を持ちます。

Schemeを保存する理由は、identifier lookupごとにinstantiateするためです。環境へTypeを直接置く設計なら、polymorphic bindingのfresheningをどこか別のtableで管理しなければなりません。`lookup_source(...).scheme.instantiate(var_gen)`が、名前解決から型推論への主要なbridgeになります。

### 値、型宣言、constructorは別namespace table

`type_decls`にはname、generics、kind、body、spanを持つTypeDeclBindingを入れます。kindはAlias、Newtype、Sum、Opaqueです。`type_constructors`にはconstructor名、parent型、generics、optional payload、spanを持つTypeConstructorBindingを入れます。`Option`という型名と`Some`というvalue-level constructorを同じrecordへ押し込みません。

driverのidentifier branchは通常のvalue bindingがなければ、Some/None/Ok/Err等の特例、type constructor table、type declaration tableを順に調べます。型宣言が存在するだけのnameはvalueとして呼べないためUnknownにする経路もあります。環境のtable分割が、この分類を可能にします。

```mermaid
flowchart TD
    ENV["TypeEnv scope"] --> VB["bindings: value → Binding/Scheme"]
    ENV --> TD["type_decls: type name → declaration"]
    ENV --> TC["type_constructors: constructor → parent/payload"]
    ENV --> SM["surface metadata"]
    ENV --> IM["imports / namespace aliases"]
    ENV --> P["parent TypeEnv"]
    P --> O["outer scope tables"]
```

### `enter_scope`はcloneした親をBoxにする

`enter_scope(&self)`はcurrent tableを空にした新TypeEnvを作り、`parent: Some(Box::new(self.clone()))`を設定します。親へのshared referenceを持つarena型環境ではなく、親環境をdeep cloneして所有するpersistent chainです。borrow lifetimeを単純にできる一方、scopeへ入るたび環境全体のclone costがあります。

新scopeのimports tableも空ですが、lookup helperはparentへ再帰するため外側のimport状態は見えます。current scopeで同名valueをinsertすればlookupはcurrentを返します。`exit_scope(self)`はselfを消費し、Boxから親を取り出して返します。多くのdriver codeはlocal `block_env`を作ってそのまま捨てるため、明示exitを使いません。

### ウォークスルー17――block shadowing

<!-- walkthrough -->

outer envへ`x : Int`をinsertし、`enter_scope`してinnerを作ります。inner自身のbindingsは空なので、`lookup("x")`はparent cloneのIntを返します。innerへ`x : Bool`をinsertすると、同じlookupはcurrent tableのBoolを返します。innerを捨ててもouter envはIntのままです。

innerからouterへ新規bindingを伝播する設計ではありません。block localがblock外へ漏れないのは、名前を後で削除するからではなく、別TypeEnvを使い捨てるからです。ただしsolverとTypeVarGenはInferStateから共有mutable borrowされるため、block内で生じたsubstitutionやfresh IDは外側runにも残ります。lexical name scopeとsolver lifetimeは一致しません。

### `lookup`と`lookup_source`

`lookup`は純粋なlexical検索です。`lookup_source`はまずlookupでBindingを得て、同名のSurfaceMetadataを取得し、import状態を計算してvisibility policyを適用します。Public、Prelude、Userは可視、Importedは対応するname/namespaceがimport済みなら可視、Internalは不可視です。

root segment、owner namespace、alias targetまで調べるため、単にBinding.imported flagを見る関数ではありません。driverのsource identifier解決は`lookup_source`を使います。内部helperが環境tableに登録されていても、Reml sourceから直接参照できないようにする境界です。

型推論だけを単体testする時に、`env.lookup`で成功したからといってsourceでも見えると思い込みません。surface metadataが欠けていれば`lookup_source`は`?`でNoneになります。`insert`はuser metadataも同時に入れますが、tableを内部操作する新helperを作る時は二mapの同期が必要になります。

### 環境の自由変数をもう一度読む

current scopeのbindingsだけでなくparentも再帰します。scheme.tyとscheme.constraintsのTypeを集めますが、quantifierを除きません。この実装はgeneralize_typeの差集合へ直結します。TypeEnvを単なるsymbol tableとして読まず、polymorphismの境界を決める計算主体としても見ます。

## 15. surface metadata――型が存在することとsourceから見えること

<!-- book-anchor:typeck-module-facade -->

SurfaceMetadataはowner_namespace、role、visibility、optional canonical_nameを持ちます。roleはCanonicalPublic、InternalHelper、PreludeBuiltin、UserDefinedです。visibilityはPublic、Imported、Prelude、Internal、Userです。roleとvisibilityは似て見えますが、前者が名前の位置づけ、後者がsource resolver policyです。

stdlibの型や値はregistry helperから大量に環境へ入ります。V06では個別registryの一覧へ踏み込みませんが、caller境界は重要です。module環境初期化時にprelude typesを適用し、prelude valuesを登録します。これによりsourceに宣言がなくても`Some`等を解決できます。ただしinternal helperまでsource公開するわけではなく、metadataがfilterします。

`mark_local_types_as_stdlib_prelude`はcurrent scopeのtype declarationsとconstructorsを走査し、ownerを`frontend.stdlib.type_registry`、roleをPreludeBuiltin、visibilityをPrelude、canonical nameを自身へ設定します。tableに登録した後からsurface意味を付ける二段階APIです。

### import metadata

`mark_imported(name)`はimported_namesへ入れます。namespace aliasはalias名setとalias→target mapの両方へ入ります。検索helperはparentにも再帰します。`is_imported_namespace_target`は、target完全一致だけでなく、imported prefixの後が`.`から始まるsubnamespaceも認めます。

この情報は型の等価性を変えません。`std.foo.Bar`が見えるかどうかを決め、見えたBindingのschemeからTypeを得ます。名前解決と型推論が同じdriver branchに並ぶため混同しやすいですが、visibility failureはunify mismatchではありません。

### ウォークスルー18――internal helper

<!-- walkthrough -->

envへ`internal.text_builder.builder : Unit`をinsert_with_surfaceし、visibility Internalを付けます。`lookup`ならBindingを返しますが、`lookup_source`はfalseになりNoneを返します。identifier branchはその後のbuiltin/constructor fallbackにも該当しなければunresolved violationとUnknownを作ります。

この時、型は環境に「ある」状態です。しかしsource resolver contractでは「見えない」状態です。debugでtable dumpだけを見て「登録済みなのにbug」と判断せず、surface metadataとlookup APIを確認します。

### 現行補足――2026-08-24 RTUCEH追補――標準テキスト束縛をfailure carrierまで型付けする {#rtuceh-v06-text-surface}

標準ライブラリsurfaceは関数名だけでなく、引数、戻り値、effect、constructor identityを一組で登録します。`std.text.replace`、`std.text.unicode.normalize`、`std.text.unicode.to_casefold`は`Result<Str, UnicodeError>`を返し、`mem / unicode` effectを持ちます。裸の`Str`として登録すると、runtimeの失敗をMIR値へ保存できず、sourceの`match`も型検査できません。

`NormalizationForm`の正準constructorは`Nfc/Nfd/Nfkc/Nfkd`で、大文字形は互換aliasです。`Bytes.from_list(List<Int>)`は各値の0〜255範囲を検査して`Result<Bytes, UnicodeError>`を返します。型査読ではcanonical path、type fingerprint、failure envelope、effectをtyped contract projectionと比較し、表面登録だけが先行しないことを確認します。

<!-- racpeh-current-edition-20260825 -->

### 現行補足――RNDPECH追補: MigrationPlanとShutdownModeの型契約

migrationの正準型はfrontendの実在契約に合わせて`MigrationPlan<T>`へ統一しています。型引数なしの仕様表記を別のnominal typeとして残しません。MIRで公開した最小plannerは`Schema<Json>`から`MigrationPlan<Json>`を返しますが、generic型表面を任意の`T`に対するnative実行保証へ読み替えません。

TCPの方向別終了は`ShutdownMode::{Read, Write, Both}`というsum typeで表します。`close`と同じUnit操作へ畳まず、half-closeの方向を型付きconstructorとしてruntime ABI tagへ渡します。

### 現行補足――RDEPETH追補: Plugin.invokeとDSL descriptorの型境界 {#rdepeth-v06-plugin-types}

公開`Plugin.invoke`はplugin identity、entrypoint、bytes payload、実行上限、および結果または分類済み失敗を型検査します。DSL export descriptorは関数signature、effect、capability、Stageを共有し、source宣言とmanifestのdriftの検出をinvoke時まで遅らせません。文字列IDが型として正しくてもtrustやavailabilityまで証明するわけではないため、型検査の成功とadmissionの成功を別判定に保ちます。

## 16. `TypecheckConfig`――一runのpolicyとglobal default

TypecheckConfigはeffect_context、type_row_mode、recover、experimental_effects、runtime_capabilities、native_target、trace_enabledを持ちます。core inferenceだけを扱うように見えるV06でも、entryのearly gateやtrace、後続のreportへ影響するため、その境界を理解しておきます。

DefaultではTypeRowMode::Integrated、RecoverConfigのdefault、experimental_effectsはfalse、runtime capabilitiesは空、native targetはなし、traceはfalseです。builderは各fieldをOptionで保持し、build時に同じdefaultへ落とします。unit testでは、builder defaultとstruct defaultの代表値が一致することを確認します。

### global OnceCell

module staticの`GLOBAL_TYPECHECK_CONFIG: OnceCell<TypecheckConfig>`があります。`install_config`はsetを一度だけ許し、二回目はAlreadyInstalledになります。`config()`は未設定ならTypecheckConfig::defaultで初期化し、static referenceを返します。

```mermaid
flowchart TD
    C["config()"] --> Q{"OnceCell initialized?"}
    Q -->|no| D["insert TypecheckConfig::default"]
    Q -->|yes| R["return existing reference"]
    I["install_config(custom)"] --> S{"set succeeds once"}
    D --> X["later install_config fails"]
    S --> R
```

`config()`を先に呼んだ場合もcellが初期化されるため、後からcustom configをinstallしようとしても失敗します。test processやlong-lived toolでglobal accessorを使う時は、呼び出し順がstatefulになります。一方、`TypecheckDriver::infer_module`はconfig referenceを明示的な引数として取るため、core driver testではglobalだけに依存せず設定を渡せます。

### experimental effect gate

infer_module_from_astの冒頭では、experimental_effectsがfalseの場合にAST内にexperimental effect syntaxがあるかを検出します。違反が一件以上あれば、その場でcompressed violationsを持つreportを返します。solver、env、module/function推論へは進まず、constraints、used_impls、qualified call tableは空のまま、typed/MIRもdefaultになります。

このearly returnを知らずにeffectを含むfixtureでcore inferenceのmetricsが0になる理由を調べても、実際にはliteral branchに到達していません。V07のpolicy詳細とは別に、V06では「entry gateが型推論のdata flowを丸ごと短絡する」という事実を押さえます。

### trace

trace_enabledならdriver開始時などにeprintlnで情報を出します。TypecheckMetricsとは別経路で、traceは永続的なreport fieldではありません。debug outputを増やす時、公開telemetry schemaへ入れるのか、一時traceにするのかを選ぶ必要があります。

## 17. driver entry――ASTなしとASTありを分ける

<!-- book-anchor:typeck-driver-inference -->

`TypecheckDriver::infer_module`は`Option<&Module>`を受け取ります。Someならprivateなinfer_module_from_astを呼び出し、Noneならdefault reportへ`ast_unavailable` violationを一件追加して返します。parser recoveryがASTを作れなかったケースを、panicやempty successにしないAPIです。

None branchでは型推論を試しません。したがって、AST unavailableとunresolved identifierは異なるphase failureです。前者はmodule tree自体が存在せず、後者はASTを走査できたものの環境に名前がありません。

### report accumulatorの初期化

ASTありbranchはmetrics、functions、violations、typed_module、dict_ref_drafts、all_constraints、default_argsを空で作り、must-await function集合を収集します。その後effect gateを通過してからsolver、TypeVarGen、module TypeEnv、Unicode shadow trackerを一つずつ作ります。

```mermaid
sequenceDiagram
    participant API as infer_module
    participant D as infer_module_from_ast
    participant E as module_env
    participant S as solver/var_gen
    participant F as function passes
    participant R as TypecheckReport
    API->>D: Some(module), config
    D->>D: init accumulators / early gate
    D->>S: create shared solver + generator
    D->>E: prelude/import/type/function registration
    D->>F: infer declarations and bodies
    F->>S: record constraints + immediate unify
    D->>R: finalize typed nodes and summaries
```

all_constraintsはmodule declarationsや各functionでlocalに集めたVecをappendして作ります。solverはそれらのscopeごとに作り直さず、run全体で共有されます。TypeVarGenも共有です。envはmoduleのものをbaseとして関数ごとにcloneします。このlifetime配置を理解すると、どのstateが関数間で持続するかが見えます。

### default argumentsのpre-scan

module.functionsを最初に走査し、parameterごとのdefault expressionと、Var patternであればその名前をDefaultArgInfoへ保存します。これはcall inferenceが後からnamed/default argumentsを扱うための事前indexです。body推論より先にsignature周辺を集める典型例であり、source順に一回だけ処理する単純なinterpreterではありません。

### ウォークスルー19――ASTなしreport

<!-- walkthrough -->

`infer_module(None, &config)`を呼び出します。返るreportはDefaultから始まり、violationsにはast_unavailableだけが入ります。型変数は払い出されず、constraintもfunction summaryもありません。この結果を「型エラー0件」とだけ数えるconsumerは誤ります。violationsのkindを見て、前段の不成立を区別する必要があります。

## 18. module環境の初期化とpre-registration

driverは空のenvを作った後、概ね次の順で登録・検証します。prelude types、prelude values、use imports、type declarations、module functions、type declaration body validation、function declarations、impl methodsの順です。その後trait/effect関連のindexと検証も続きますが、詳細はV07へ譲ります。

なぜbodyを読む前にfunctionを登録するのでしょうか。後で定義された関数への参照や相互参照を、source一巡の局所状態だけに依存せず解決するためです。function signatureにannotationがなければfresh Typeを使う経路もあり、pre-registrationで作ったschemeとbody inferenceの結果を制約で接続します。

stdlib registryの個別name/typeは本巻では列挙しません。重要なのは、user function推論を開始する前にmodule_envがprelude、imports、user declarationsを含むこと、そして関数ごとのenvがこのmodule_envのcloneから始まることです。

### module-level let/const/var

module declarationsが非emptyなら、一つのFunctionStats、constraint Vec、module FunctionContext、LoopContextを作ります。各Let/Const/VarでInferStateを短く組み立て、`infer_binding_with_value`を呼び出します。値をfinalizeしてTypedModuleBindingへ追加します。Letにはmutable false、Varにはtrue、Constには必須annotationを渡します。

各declaration後にsolver.substitutionをcloneしてtyped valueをfinalizeします。一方module_decl_constraintsはloop終了後all_constraintsへappendします。つまりtyped bindingの確定とreport用constraint集約のタイミングは別です。

### 共有solverの利点と注意

同じrunの中で、schemeやpre-registered signatureが共有するTypeVariableを一貫して解けます。一方、一つの関数でerrorに至るまでに入ったpartial substitutionが後続の推論へ残る可能性があります。solverをfunctionごとに隔離する設計ではありません。error recoveryの影響範囲を調べる時は、loop iterationだけでなくsolver constructionの位置へ戻ります。

## 19. `InferState`――再帰推論へ渡す参照の束

InferStateはenv、var_gen、solver、constraints、stats、metrics、violations、dict_refs、context、loop_contextを持ちます。ほとんどがmutable referenceで、FunctionContextだけがCopy可能なviewとして入ります。式を再帰的に処理するたびに同じ参照群から新しいInferState literalを作るコードが多いです。

```rust
struct InferState<'a, 'ctx> {
    env: &'a mut TypeEnv,
    var_gen: &'a mut TypeVarGen,
    solver: &'a mut ConstraintSolver,
    constraints: &'a mut Vec<Constraint>,
    stats: &'a mut FunctionStats,
    metrics: &'a mut TypecheckMetrics,
    violations: &'a mut Vec<TypecheckViolation>,
    dict_refs: &'a mut Vec<DictRefDraft>,
    context: FunctionContext<'ctx>,
    loop_context: &'a mut LoopContextStack,
}
```

このstructは推論結果を所有せず、処理中のstateへのborrowを束ねます。TypedExprDraftがreturn valueとなり、side effectsはconstraint、substitution、metrics、violations等へ分散します。関数signatureだけを見て、純粋な`Expr -> Type`変換だとは考えません。

```mermaid
flowchart TD
    I["InferState"] --> E["&mut TypeEnv"]
    I --> G["&mut TypeVarGen"]
    I --> S["&mut ConstraintSolver"]
    I --> C["&mut Vec<Constraint>"]
    I --> ST["&mut FunctionStats"]
    I --> M["&mut TypecheckMetrics"]
    I --> V["&mut Vec<Violation>"]
    I --> D["&mut DictRef drafts"]
    I --> FC["FunctionContext"]
    I --> L["&mut LoopContextStack"]
```

### `infer_expr_with_state`の共通prologue

関数冒頭ではstate fieldをlocal reborrowし、stats.typed_exprs、metrics.typed_exprs、ast_nodesを一つ増やします。さらに`expr.span.len()`をtoken_countへ加えます。名前はtoken_countですが、実際に渡しているのはspan byte lengthであり、source tokenization結果のtoken個数ではありません。metric labelと計測実体の差を明記しておきます。

すべてのExprKind branchに入る前に増えるので、Unknown fallback branchもtyped expressionとしてcountされます。recovery中の値を含むmetricsであり、成功した式だけの件数ではありません。

### nested scopeで変わるもの

lambda、block、match armは`env.enter_scope()`で新しいスコープを作り、その参照をnested stateへ渡します。他のmutable stateは親と同じものを渡します。したがって名前bindingは局所化されますが、constraints、solver、metrics、violations、dict refsは親と合流します。

この構造を図の全部同じ矢印として読まず、envだけ「新しい値、parentにclone」を挟むと理解します。scope bugとconstraint leakを切り分けやすくなります。

## 20. literalとidentifier――葉で型が決まる時、名前から得る時

literal branchはscalarとcompositeで挙動が違います。scalarなどのdefault branchでは`type_for_literal`へ渡し、対応するBuiltinまたはTypeを直接返します。tupleは各elementを再帰推論し、現在のsubstitutionを適用したelement typesから`Tuple<...>` Appを作ります。

arrayはfresh element typeを一つ作ります。各elementを推論するたび`literal.array.element` constraintをrecordし、そのelement型と共通element型を即時unifyします。最後にelement variableへsubstitutionを適用し、Slice variantを作ります。空arrayならfresh variableが未解決のまま`['tN]`になり得ます。

setも同様ですが、結果は`Set<T>` Appになります。recordはfield typesから`Record<...>`を作り、named recordならdeclのgeneric数だけfresh argsを作ってalias展開やconstraintを通します。composite literalは「構文だけで型が決まる葉」ではなく、子の関係を集める小さな推論器です。

### ウォークスルー20――配列literal

<!-- walkthrough -->

`[1, 2, 3]`でelement_tyを`'t30`とします。1の型Intをrecordし、`unify('t30, Int)`でentryを入れます。2の時は、unify冒頭で`'t30`へsubstitutionを適用してInt/Intとなり成功します。3も同様です。resultはSlice(Int)、表示は`[Int]`になります。

`[1, true]`なら第一要素で`'t30 := Int`となり、第二要素でexpected Intとactual BoolがMismatchになります。constraint Vecには両要素のEqualが残り、solverには第一要素のentryが残ります。result Typeを作る時もelement_tyへapplyしてIntとなるため、typed array自体は[Int]表示を持ちながらviolationを伴う可能性があります。

### identifier lookup

Identifierはまず`env.lookup_source`を呼びます。成功すればbinding.scheme.instantiate(var_gen)を実行し、その後solver substitutionを適用します。多相関数の利用ごとにfresh化する位置がここです。

lookup失敗時にはSome、None、format、Ok、Errのbuilt-in constructor fallbackがあります。Someはfresh Tを受け取りOption<T>を返すArrow、NoneはOption<T>、Ok/Errはsuccess/error双方のfresh Typeを作ります。次にnamespace alias、Type constructor、Type declarationを検査し、どれにも該当しなければunresolved violationを記録し、stats/metricsを増やしたうえでBuiltin Unknownを返します。

`Reml`やimported namespace aliasはvalue Typeが決められないためUnknownになりますが、unresolved violationは出しません。type declaration name単独もUnknownになります。Unknownを返す経路がすべてerrorとは限らない点に注意します。

### ウォークスルー21――未解決identifier

<!-- walkthrough -->

`missing`を推論します。lookup_sourceはNoneであり、特例名でもnamespaceでもconstructor/type declarationでもありません。driverはspanとnameを持つvalue_unresolved_ident violationをpushし、FunctionStatsのunresolved_identifiersとTypecheckMetricsの同counterを増やし、TypedExprDraft::IdentifierのtyをUnknownにします。

これによりtyped treeは作れます。後でfinalizeしてもUnknownはVarでないためsubstitutionで変わりません。consumerはtyped nodeのUnknownだけでなくviolationsを見て根本原因を伝える必要があります。

### module path

ModulePathもrenderした完全名でlookup_sourceし、失敗すればlast segmentでSome/None/format/Ok/Err/constructorを試します。見つからなければunresolved violationとUnknownになります。最終的にはIdentifier draftへlowerし、std API IDを付けます。同じ見た目の名前でもAST kindによってlookup keyとfallbackの仕方が違います。

## 21. binary expression――operatorごとの期待型を関係へする

binary branchは左右を再帰推論し、metricsのbinary_expressionsを増やします。operator classに応じて数値、比較、論理、文字列などの規則を適用し、constraintをrecordしてunifyを呼びます。ここで本質的なのは、operatorがresult型を単独で返すだけでなく、operand型へ要求を課すことです。

`1 + 2`なら両operandはIntで、numeric ruleに整合します。`x + 1`でxがfresh Varなら、Intとの関係からxを具体化できます。`true + 1`ならBuiltin mismatchがviolationになります。comparisonはoperand同士を揃えつつresultをBoolにし、logical operatorはoperandにBoolを要求する、といったbranch差があります。

constraint keyはmetrics breakdownへ文字列として入ります。solver errorの種類とは別分類です。同じEqual constraintでも`literal.array.element`とbinary由来ではmetric keyが違い、debugで生成地点を絞れます。

### constraint→unifyの定型

driver各所では次の順が繰り返されます。

1. stats.constraintsを増やす。
2. metrics.record_constraint(key)。
3. constraints.push(Constraint::equal(...))。
4. metrics.record_unify_call()。
5. `unify_with_span`。

この五つは一つのhelperへ完全統合されていません。新branchで一部を忘れる余地があります。review時には最終型だけでなく、stats、metrics、constraint graph、diagnostic spanを同時に確認します。

### ウォークスルー22――`x + 1`

<!-- walkthrough -->

lambda parameter xを`'t40`とします。identifier lookupはsimple schemeから同じVarを返します。literal 1の型はIntです。binary ruleが`'t40`とIntの関係をrecordしてunifyすると、`'t40 := Int`になります。binary resultも適切なnumeric型となり、lambda全体はsubstitution適用後に`(Int) -> Int`と表示できます。

constraint VecのEqualにはpush時の`'t40`とIntが残ります。telemetry graphは未置換のlabelを表示する可能性がある一方、final typed expressionはsubstitution適用後のIntを表示します。二つの出力時点が違います。

## 22. call inference――calleeをArrowへ合わせる

callでは、callee expressionの型が何であれ、引数列を受けfresh resultを返すArrowと一致することを要求します。calleeがすでに`(Int)->Bool`ならargumentsとresultが具体化されます。calleeがfresh Varなら、callの形そのものがそのVarをArrowへbindします。

ただしlambda argumentを含むcallはexpected signatureの逆流が必要になります。driverは通常引数を先に推論し、callee Arrowを確立し、非lambda引数をunifyした後、expected parameterがArrowならlambdaをそのsignatureで再推論する二段階を持ちます。この工夫が`map(xs, |x| x + 1)`のようなcontextual typingを支えます。

```mermaid
sequenceDiagram
    participant C as call branch
    participant A as ordinary args
    participant F as callee type
    participant S as solver
    participant L as lambda args
    C->>A: infer non-lambda/initial args
    C->>F: infer callee
    C->>S: unify callee with Arrow(params, fresh result)
    C->>S: unify ordinary args with expected params
    C->>L: re-infer lambda with resolved expected Arrow
    L->>S: unify lambda params/result
    S-->>C: resolved call result
```

### なぜlambdaを二度扱うのか

annotationのないlambdaを単独で推論するとparameterはfresh Varになります。それでも多くの場合は後からunifyできますが、body内のoverloadやoperator、nested callがexpected parameter typeを早く必要とすることがあります。callee signatureから得たArrowをlambda scopeへ先に流せば、parameter bindingへexpected Typeを置いてbodyを推論できます。

driverには`ExpectedLambdaSignature { params, result }`というborrow viewと`infer_lambda_with_expected_signature`があります。expected parameter数、annotation、body resultを照合しつつTypedExprDraftを作ります。通常lambda branchとは別経路なので、新しいlambda featureを追加する時は双方の同期が必要になります。

### ウォークスルー23――`id(1)`

<!-- walkthrough -->

identifier idのschemeをinstantiateして`('t50)->'t50`を得ます。argument 1の型はIntです。call result用に`'t51`を作り、calleeを`(Int)->'t51`相当のexpected Arrowとunifyします。parameter比較で`'t50 := Int`となり、result比較で`'t51`もIntへつながります。最終call typeはIntになります。

二回目のid(true)ではidentifier lookupがschemeを再instantiateし`'t52`を作ります。前の`'t50`を再利用しないためBoolへbindできます。多相性はcall branchの特例ではなく、identifier lookup時のScheme instantiateとcallのArrow unifyの組合せで成立します。

### ウォークスルー24――`map(xs, |x| x + 1)`

<!-- walkthrough -->

概念上mapの型を`(Array<A>, (A)->B) -> Array<B>`とします。xsを先に推論してArray<Int>がわかれば、callee ArrowとのunifyでAがIntになります。第二argumentがlambdaであることを記録し、expected parameter `(Int)->B`を使ってlambdaを再推論します。lambda envへx:Intをbindするので`x + 1`のnumeric checkを具体型で行えます。body result IntとBをunifyし、call resultはArray<Int>になります。

実際のstdlib surface型やArray/Slice表現はregistryと特例に依存しますが、情報の向きはこのとおりです。通常引数がcalleeのgenericを狭め、その結果がlambda parameterへ逆流します。

### arityとnamed/default arguments

driverは単純なpositional Vecだけでなくnamed/default argument情報も扱います。entryで作ったDefaultArgInfoやfunction metadataを使い、missing/duplicate/unknown nameを検証します。V06では個別policyを網羅しませんが、最終的にordered argument typesをcallee Arrow parametersへ対応付ける点は同じです。

call inferenceを変更する時は、positionalだけのhappy path testでは不十分です。lambda argument、default、named、arity mismatch、Unknown callee、qualified call tableへの影響を分類します。

### 現行補足――RACPEH現行版追補: Future・Task・Actorの型境界

<!-- book-anchor:racpeh-v06-async-type-contracts -->

`spawn`と`TaskScope.spawn`は完了済み値`T`ではなく`Future<T>`を受け取り、`join_task`が`Result<T, AsyncError>`を一度だけ返します。値を直接spawnする旧形は`type.mismatch`で拒否します。`Future.map`は`Future<A>`と`A -> B`から`Future<B>`を作り、MIR drive時にmapperを一度だけ評価します。

channelの`send`/`receive`とactorの`ask`/`ask_with`は同期Resultへ縮退させず、Future内の`AsyncError`を保持します。`ask`は`Message == Reply`の限定入口、`ask_with`はdecoderでReplyを独立させます。型登録の存在はcallback実行やengine対応の証拠ではないため、compile-failと公開実行oracleを対にします。

## 23. lambda――scopeを作り、parameterとbodyをArrowへ束ねる

通常のLambda branchは、まずcapture候補を調べ、lambda_envを`env.enter_scope()`で作ります。各parameterはannotationがあればTypeへ変換し、なければfresh_typeを割り当てます。そのTypeをsimple schemeとしてpatternごとlambda_envへbindします。parameterをここで汎化しないため、body内の同じparameter利用は同じ未知量を共有します。

bodyをnested InferStateで推論した後、`Type::arrow(param_types, body_result.ty.clone())`を作ります。lambda自身のTypeはこのArrowであり、TypedExprKindDraftにはparameter binding、return annotationのrender文字列、body draft、capturesを保存します。

### return annotation

通常branchの抜粋だけを見るとret_typeを表示用に保存する処理が目立ちます。expected signature経路では、body型と、return annotationまたはexpected resultとのEqualをrecordしてunifyします。function-level returnも`infer_function`で同じようにconstraintとunifyを行います。annotationは単にtyped outputへ文字列を写すものではなく、推論結果を検証・具体化する入力です。

annotationからTypeを作る`type_from_annotation`はaliasやgeneric map、環境を参照し、失敗時にviolationを追加し得ます。source spellingとsolver Typeの変換境界を通ります。annotationの文字列比較で型一致を決めません。

### capture type

capture検出結果のnameをouter envでlookupし、binding.scheme.tyをcloneします。見つからなければUnknownになります。ここではinstantiateではなくscheme.tyのcloneを使う地点があります。captured polymorphic valueをどう表すか、最終capture typeへsubstitutionをどう当てるかはfinalizationまで含めて読みます。

mutable captureはunsupported violationを出しつつdraftへmutable=trueで残します。型推論が問題を検出した時にtree構築を直ちに中止しない代表例です。

### ウォークスルー25――annotation付きlambda

<!-- walkthrough -->

`fn(x: Int) = x`ではparameter TypeはfreshではなくIntとなり、envへx:Intをbindします。body identifierもIntです。lambdaは`(Int)->Int`になります。`fn(x: Int) = true`なら`(Int)->Bool`であり、parameter annotationだけではreturnをIntにしません。

`fn(x: Int) -> Bool { x }`のようにreturn annotationがBoolでbodyがIntなら、return constraintからMismatch violationがbody spanへ結び付きます。typed draftは残り、finalization時に現在のsubstitutionを反映します。annotation mismatchがparser errorではなくtype violationになる経路です。

### expected signature経路

`infer_lambda_with_expected_signature`はparameterごとに、明示annotation、expected.params[index]、fresh_typeの優先順でTypeを選びます。body推論後、bodyにviolationがなくUnknownであり、expected resultがconcreteならexpected resultをbody_tyとして採用するrecoveryがあります。return annotationがあればそれと、なければexpected.resultとbody_tyをunifyします。

expected parameter数よりlambda parameterが多い場合、余分なparameterはfreshになります。このhelperだけがarity violationを最終判断するとは限らず、call側のArrow unifyも関係します。contextual typingとarity checkを同じ一行にまとめません。

## 24. block・if・match――複数経路の結果型を一つにする

blockは独立したTypeEnv scopeを作り、statementを順に処理します。Let/Const/Varなら`infer_binding_with_value`でenvを増やし、expression statementならそのTypeをlast_tyとし、tail候補を更新します。最後のstatementがexpressionならtyped statement列からpopし、tailだけを正本にします。そうでなければtailをNone、block TypeをUnitにします。

このpopは同じeffectful expressionをstatementとtailへ二重loweringしないためです。AST上の収納形式とtyped/MIRの正本形式が異なります。型だけ見れば最後のexpressionの型ですが、tree ownershipにも意味があります。

```mermaid
flowchart TD
    B["block statements"] --> S["new block_env"]
    S --> L["let/var: infer + bind into block_env"]
    S --> E["expr: update last_ty and tail candidate"]
    E --> Q{"last statement is Expr?"}
    Q -->|yes| T["remove duplicate stmt; tail is canonical"]
    Q -->|no| U["tail=None; type=Unit"]
```

returnやbreakを見た後のstatementにはcontrol_flow_unreachable violationを出すが、loopは続けてtyped draftを作ります。deferは別Vecにも保存します。block inferenceはTypeだけでなくdict refs、tail、defers、typed statementsを返す専用result structを使います。

### if/else

conditionを推論し、Boolとして妥当かをcheckします。`check_bool_condition`はBuiltin Boolなら通し、UnknownとVarも回復上通します。それ以外をviolationにします。solverで必ずBoolへbindする方式とは異なるため、fresh condition VarがこのhelperだけでBoolになるとは限りません。

thenとelseの結果型は、両方存在する場合に関係付け、expression全体の型を決めます。elseなしならUnitやbranch policyが関係します。branch内scope、control-flow exit、Unknown fallbackも考慮されます。一般論の「両branchをunifyする」だけではcurrent recovery detailを説明し切れません。

### match

matchはtargetを推論し、各patternから未解決targetへのhintを与え、exhaustivenessを解析します。armごとにenv.enter_scopeし、patternをtarget Typeに対してvalidateし、pattern bindingをarm envへ入れます。guardは推論してBool checkします。body resultはcontrol flow exitでなければ他arm resultとEqual/unifyします。

Unknown branchへのrecoveryが細かいです。既存arm TypeがUnknownだがそのbranchにviolationがなく、新bodyがconcreteならconcreteへ置き換えます。逆も特別扱いします。最後にもviolationのないconcrete candidateを探し、conflictがなければUnknownの代わりに採用します。単純なfold-unifyより、回復中に有用な型を保つpolicyが入っています。

### ウォークスルー26――block tail

<!-- walkthrough -->

`{ let x = 1; x }`ではblock_envへxのschemeを入れ、最後のxを推論してIntをlast_tyとし、xをtail_exprにします。typed statementsにはletだけが残り、xはtailへ一回だけ入ります。block TypeはIntになります。`{ let x = 1; }`では最後がdeclarationなのでtailはなく、TypeはUnitになります。

外側envからxは見えないが、block内推論で作られたsolver substitutionは共有されます。この二層を同時に追います。

### ウォークスルー27――match armの型不一致

<!-- walkthrough -->

Bool targetに対し`true => 1`、`false => "no"`があるとします。第一armのresultであるIntをarm_typeへ保存します。第二armのresultであるStrとEqualをrecordしてunifyするとMismatchになります。violation spanは第二armのbodyです。exhaustivenessはtrue/false双方があれば別途成立し得ます。網羅性とresult型整合性は独立した検査です。

型不一致があってもtyped matchを作り、現在選ばれたresult Typeを持たせます。consumerはviolationsなしを成功条件として扱う必要があります。

### 現行補足――RFESH追補: propagate制約とpanic-bearing Scheme {#rfesh-v06-inference}

postfix `?`を見た時点でoperandを開くだけでは足りません。driverは`Option<T>`または`Result<T,E>`というcarrier制約と、最内boundaryが`Option<U>`または`Result<U,E>`であるというreturn requirementを結び付けます。戻り値注釈がないfunction/lambdaではrequirementをbody inference後まで保持し、外側functionへ誤って伝播させません。error型変換は単一化で暗黙に許さず、`map_err`等のsource変換を要求します。

`Option.expect`と`Result.expect`のprelude Schemeは`panic` effectを持ちます。call graphの潜在effectへ伝播するため、`@no_panic`は直接callだけでなくtransitive calleeも拒否できます。unknown/dynamic calleeはpanic不在を証明できない限りfail-closeです。walkthroughの入口索引はpropagate requirement収集、return boundary stack、prelude expect binding、Scheme effect row、safety contract post-passです。

## 25. let・var・annotation・pattern――推論結果を環境へ戻す

`infer_binding`と`infer_binding_with_value`は大筋を共有します。後者はTypedExprDraftも返し、mutable flagとvalue restriction報告を扱います。module/blockのlet/varは後者を使い、宣言走査の一部は前者を使います。

処理順は次の通りです。

1. direct recursionを検出する。
2. lambdaへのbindingならfunction contextを名前付きにする。
3. value expressionを推論する。
4. current substitutionをcloneしvalue Typeへapplyする。
5. annotationがあればTypeへ変換・applyし、resolved valueとunifyする。
6. duplicateやpattern/type整合を検査する。
7. `scheme_for_binding`でgeneralizeまたはsimpleを選ぶ。
8. patternをschemeでenvへbindする。

```mermaid
flowchart LR
    V["value Expr"] --> I["infer draft Type"]
    I --> A["apply current substitution"]
    AN["optional annotation"] --> U["unify annotation and value"]
    A --> U
    U --> P["validate pattern"]
    P --> S{"scheme_for_binding"}
    S -->|generalize| G["quantified Scheme"]
    S -->|simple| M["monomorphic Scheme"]
    G --> E["bind pattern into TypeEnv"]
    M --> E
```

annotationがある場合、unify後のfinal_tyはannotation側へcurrent substitutionを適用したものになります。mismatchでもunify_with_spanはResultを返さずviolationをpushするだけなので処理は続きます。annotationを「正解として強制上書き」するように見えるが、violationを伴う可能性があります。

### pattern binding

patternは1個のVarとは限りません。tuple、record、constructorなどへschemeまたは分解したTypeを配るhelperがあります。duplicate name、regex target、binding conflictも同じ段階で検査します。`let (x, y) = pair`では、value全体のTypeから要素の対応関係を把握して、各名前を環境へ入れる必要があります。

V06ではpattern exhaustivenessの全アルゴリズムは扱いませんが、「bindingはname→final_tyを1回insertするだけではない」ことを押さえます。TypeEnv APIは単純でも、driverのpattern traversalが複雑さを引き受けます。

### ウォークスルー28――annotation mismatch

<!-- walkthrough -->

`let x: Bool = 1`を考えます。value literalの型はIntであり、substitutionを適用した後もIntのままです。annotation parserからはBuiltin Boolを得ます。`unify_with_span(env, solver, Bool, Int, annotation.span, violations)`はalias展開後にsolver.unifyを呼び、Mismatchを得ます。その結果、noteはNone、substitution適用済みのexpectedをBool、actualをIntとしてtype_mismatch violationを作ります。

その後、final_tyはannotationのBoolへsubstitutionを適用したBoolとなり、scheme作成とbindingは続きます。したがって後続ではxがBoolとして見える一方、reportにはviolationがあります。このrecovery policyにより、1つの誤りが後続を無制限に汚染するのを抑えますが、typed treeだけを見て成功と判断してはいけません。

## 26. value restriction――いつ多相化しないか

`scheme_for_binding`は、annotationがあるかvalueがnon-expansiveであれば`generalize_type`を、それ以外であれば`Scheme::simple`を返します。non-expansiveとみなされるのは、literal、lambda、identifier、module path、fixity literalです。composite literalは、全要素およびfield valueが再帰的にnon-expansiveなときだけtrueになります。

call、binary、blockなどはdefaultでfalseです。評価時に計算やallocation、副作用を伴い得る式は、無条件には多相化しません。一般にvalue restrictionは、mutable stateとpolymorphismの危険な組み合わせを避けるための規則です。current codeでは、構文分類とannotationの有無によって実装されています。

### annotationの扱い

type annotationがあれば、expressionがexpansiveであってもgeneralizeするbranchに入ります。明示型が安全性と意図を提供するというpolicyです。実際にquantifierになるのはfinal Typeのfree setからenv setを差し引いたものなので、annotationがあるだけで必ずnonemptyになるわけではありません。

### mutable bindingの報告

`infer_binding_with_value`はschemeを作った後、`should_report_value_restriction(mutable, type_annotation, &scheme)`がtrueならname付きのviolationを出します。その後、`bind_pattern_to_env`へmutable flagを渡します。これとは別に、`infer_decl`のVar branchには、annotationがない場合に直接value_restrictionを出す経路もあります。callerによって報告条件が異ならないか、testで確認する必要があります。

schemeをsimpleにした事実と、violationを出す事実は別です。expansive letは静かにmonomorphicになる場合があり、mutable varは明示的な警告や違反になる場合があります。型安全policyとUX policyを1つにまとめません。

### ウォークスルー29――non-expansive identity

<!-- walkthrough -->

`let id = x => x`のvalueはLambdaなのでnon-expansiveです。推論型`('t60)->'t60`から、envに含まれない`t60`を量化します。schemeは1つの量化変数を持ち、2回のlookupでそれぞれ別のfresh Typeへinstantiateされます。

### ウォークスルー30――expansive call

<!-- walkthrough -->

`let box = make_box()`のvalueはCallなので、annotationなしではnon-expansiveではありません。結果に`'t61`が残っていてもScheme::simpleになり、lookupごとにcloneされます。同じ`'t61`を共有するため、ある利用箇所で決まったTypeが他の利用箇所にも効きます。文字通り「型が1つしか使えない」というより、「scheme利用ごとのfresheningを行わない」というのがsource levelでの効果です。

### 水増しでない理論説明の役割

ここで理論用語を説明するのは本の分量を増やすためではありません。なぜ`is_non_expansive_expr`が必要かを理解しなければ、新しいExprKindをtrue/falseのどちらへ分類すべきか判断できないからです。たとえば、新しいrecord constructor syntaxが純粋な値構築であれば、子がnon-expansiveかを再帰的に判定する候補になります。I/Oを開始するlazy-looking syntaxであれば、単に見た目だけでtrueにしてはいけません。source branchの選択を意味へ結び付ける説明が保守可能性を生みます。

## 27. function parameter・return・summary

module function loopはmetrics.record_functionを呼び、FunctionStats、local constraints、module_envのclone、parameter binding Vecを作ります。generic parameter mapもTypeVarGenから構築します。各function parameterは、annotationがあればgeneric map付きでTypeへ変換し、なければfresh Typeとします。そのうえで、simple schemeでfunction-local envへpattern bindします。

default expressionがあるparameterは、bodyより先に推論してparameter Typeとの関係を検査します。bodyは`infer_function`へ渡されます。return annotationがあればbody TypeとのEqualをrecordし、unify_with_spanを実行します。bodyにviolationがなくTypeがUnknownであれば、annotation Typeへ置き換えるrecoveryもあります。

asyncならbody TypeをFuture相当へ包みます。yieldがあればgenerator typeへ変換するなどの文脈処理もありますが、effect/asyncの全面的な説明は別巻へ譲ります。V06では「body Typeがそのまま最終的なreturn labelになるとは限らず、function contextのwrapperを経る」という境界だけを押さえます。

### TypedFunctionSummary

summaryはname、param_typesの文字列列、return_typeの文字列、typed_exprs、constraints、unresolved_identifiersを持ちます。Type treeそのものではなく、substitution適用後のlabelを保存する観測用の要約です。function bodyの完全なtyped ASTはtyped_module側にあります。

FunctionStatsは上記の3つのcounterに加え、local_bindings、yield_ty、yield_spanを内部保持します。global metricsとfunction statsは別の粒度で同時に更新されます。sumが一致するとは限らない処理やmodule-level expressionもあります。

### ウォークスルー31――return annotationが型変数を決める

<!-- walkthrough -->

body Typeが`'t70`、return annotationがIntであれば、Equalをrecordしてunifyします。`'t70 := Int`がsolverへ入り、parameterやcaptureに同じVarが現れていればfinalizationで一緒にIntになります。annotationは結果表示だけでなく、共有variableを通じて関数内部へ情報を戻します。

bodyがBoolであればMismatch violationになります。function summaryはcurrent substitutionとrecovery policyに基づくlabelを持ち、violationsは別のarrayへ入ります。summaryの1行だけでは成功を判定できません。

## 28. alias expansionと`unify_with_span`――solver errorをsourceの問題へ戻す

core solverはApp constructor名の完全一致を見ます。`type UserId = Int`のUserIdとIntをそのまま渡せばApp/Builtinのmismatchになり得ます。そのため、driverの`unify_with_span`は左右を`expand_type_aliases`で展開してからsolverへ渡します。具体的には、alias宣言をTypeEnvから引き、generic引数mapを作り、body annotationをTypeへ変換して再帰的に展開します。

alias resolverはcycleを追跡し、問題をviolationsへ記録します。solverにTypeEnv参照を持たせず、source declaration semanticsをdriver-side normalizationに置く設計です。

```mermaid
flowchart LR
    E["expected Type"] --> AE["expand aliases"]
    A["actual Type"] --> AA["expand aliases"]
    AE --> U["solver.unify"]
    AA --> U
    U -->|Ok| S["substitution updated"]
    U -->|Err| N["Occurs/NotImplemented note"]
    N --> AP["apply current substitution"]
    AP --> V["TypecheckViolation::type_mismatch(span)"]
```

solver errorがOccursなら「変数が型に出現する」というnote、NotImplementedなら理由のnoteを付け、Mismatchならnoteなしとします。expectedとactualにはerror後のcurrent substitutionを適用してからviolationへ渡します。partial mutationがあればmessageに反映されます。

このhelperはResultをcallerへ返しません。失敗をviolationsへ変換してunitを返し、推論を続けます。call siteは成功/失敗でbranchできません。必要ならviolations lengthの前後を比較する別codeがあります。error recovery APIとしての性格を押さえておきます。

### expectedとactualの向き

helper引数の順はdiagnostic表示へ影響します。solver自体は多くのbranchが対称でも、Mismatch messageのexpected/actualはcallerの渡し方に従います。annotationの場合はannotationがexpected、valueがactualになります。array elementなどでは共通element Typeをexpectedにします。新しいcall siteではsource UXに合う向きを選びます。

### ウォークスルー32――alias経由の一致

<!-- walkthrough -->

環境に`type UserId = Int`があり、annotationのUserIdとvalueの1を比較します。annotation TypeがApp UserIdまたは宣言表現として得られ、expandがそれをalias bodyのIntへ変換します。actualもIntです。solverはBuiltin Int同士として成功します。Substitutionにentryは不要ですが、source上の異なるspellingを受理できます。

generic aliasならconstructor argumentsをgeneric nameへ対応付け、body内で置換してから再帰します。arityが一致しない場合は展開できず元のAppを残すなど、resolver branchのcurrent behaviorをtestで確かめます。

### ウォークスルー33――occurs diagnostic

<!-- walkthrough -->

expectedを`'t80`、actualを`List<'t80>`、spanをself applicationの位置とします。alias展開後も同じです。solverがOccursを返し、helperはnoteを作ります。current substitutionを左右へ適用し、type_mismatch violationへspan、expected、actual、noteを渡します。

利用者には単なる「一致しません」に加え無限型の理由が見えます。ConstraintSolverErrorをpublic diagnostic schemaへ直接漏らさず、driverがlanguage-level recordへ翻訳します。

## 29. typed draftとfinalization――代入を木全体へ確定する

推論中のTypedExprDraftは`ty: Type`を持ち、kindの子もdraftです。solverは走査中に更新されるため、先に作ったdraftのTypeが古いVarを含んでいても、その場でtree全体を書き換えません。区切りで`finalize_typed_expr(expr, &substitution)`を呼び、rootとすべての子へ代入を適用します。

関数冒頭で`let ty = substitution.apply(&expr.ty)`を得ます。kindのmatchはLiteral/Identifierの葉を移し、Field/Index/Binary/Call/Lambda/Block/Matchなどの子を再帰的にfinalizeします。lambda parameterやcaptureのTypeにもapplyしてlabel化します。最後にtyped::TypedExprを作り、tyはTypeではなく`ty.label()`というStringになります。

```mermaid
flowchart TD
    D["TypedExprDraft: Type tree"] --> F["finalize_typed_expr"]
    S["final Substitution"] --> F
    F --> RT["apply to root ty"]
    F --> CH["recurse into child drafts"]
    F --> PM["apply to params/captures"]
    RT --> O["typed::TypedExpr with String label"]
    CH --> O
    PM --> O
```

この境界を越えると型構造の一部は文字列になります。後段のMIRはtyped moduleから作られ、さらにtype label normalizationを行います。V08でtyped/MIRの全variantを読みますが、V06ではsubstitutionがType treeへ反映される最後の主要地点として理解します。

### draftを早くlabel化しない理由

推論途中で`'t0`をStringにすると、後から`'t0 := Int`が判明しても安全に更新できません。文字列置換は`'t1`と`'t10`のような衝突も起こします。Type構造のまま保持し、final substitutionを構造的にapplyしてからDisplayする設計が必要です。

### 一回applyで固定点まで解決する

Substitution::applyはVar chainを推移的に追うため、finalizationの一回の呼出しで到達可能な終端型まで解決します。未解決labelが出た時は、自由変数として意図的に残ったのか、substitution entry自体が欠けているのかを調べます。

### ウォークスルー34――古いdraftが新しい型になる

<!-- walkthrough -->

lambda body identifierのdraftを作ったとき、tyが`'t90`だったとします。その後call/return annotationでsolverに`'t90 := Int`が入ります。draft自体はmutateされません。function終了時にfinalizeすると、root lambdaのArrow、parameter TypedParam、body Identifierの各Typeへapplyされ、すべてInt labelになります。

この遅延確定により、推論中の所有権を単純にしつつtree全体の一貫性を保ちます。逆に、finalizeを通さずにdraftのlabelを外部へ出すdebug helperは、未確定値を表示することを明示すべきです。

## 30. `TypecheckReport`――成功値と問題と観測値を一つに運ぶ

TypecheckReportはmetrics、function summaries、violations、typed_module、mir、constraints、used_impls、qualified_call_tableを持ちます。DefaultとClone、Serializeをderiveします。これは「型推論の解」だけでなく、後段compilerとtoolingが必要とする複数projectionを束ねたrun resultです。

```rust
pub struct TypecheckReport {
    pub metrics: TypecheckMetrics,
    pub functions: Vec<TypedFunctionSummary>,
    pub violations: Vec<TypecheckViolation>,
    pub typed_module: typed::TypedModule,
    pub mir: mir::MirModule,
    pub constraints: Vec<Constraint>,
    pub used_impls: Vec<String>,
    pub qualified_call_table: BTreeMap<String, mir::MirQualifiedCall>,
}
```

violationsがnonemptyでもtyped_moduleやMIRが存在し得ます。recoveryを前提にしたreportであり、Rust ResultのErrだけへ全失敗を押し込めていません。consumerは目的に応じ、error severity相当のviolationがあればcode generationを止める、IDEならpartial typed dataを使う、といった判断をします。

### 終了時の組み立て

driverはfinal substitutionをcloneし、iterator stage mismatch等を追加検査します。violationsをcompressします。all_constraintsからImplBoundだけを抽出してused_implsにします。dict ref draftのTypeへfinal substitutionを適用してtyped moduleへ入れ、dictionary passingを反映します。typed moduleからMIRを作り、newtype mapやimpl registry、qualified callsを整えます。

つまりreport constructor直前にも多くのprojectionがあります。constraintsが生成された時点、typed expressionがfinalizeされた時点、dict refsが確定する時点、MIRが作られる時点は同じではありません。bugを「report生成」で一括りにせず、段階を絞ります。

### `used_impls`

all_constraintsのImplBoundのimplementation文字列をcollectするだけで、dedupはこの抜粋にはありません。順序・重複はconstraint列に依存します。実際にdictionaryの解決に成功した一覧と完全に同義ではありません。field名から保証を広げません。

### ウォークスルー35――violationを伴うtyped module

<!-- walkthrough -->

`let x: Bool = 1`を含むmoduleを最後まで推論します。bindingはrecoveryによりBool schemeでenvへ入り、typed module bindingも作られます。violationsにはtype mismatchが残ります。constraint VecにはBool/Int関係があります。metricsはexpression、constraint、unifyを数えます。MIRがpartialに作られる場合もあります。

このreportを読むtestは、単に`typed_module.bindings[0].ty == "Bool"`だけをassertしてはなりません。mismatch code/spanもassertし、「typed dataがある」ことと「programがvalid」であることを分けます。

### 現行補足――現行版追補: report validityを型で読む {#cycle2-v06-typecheck-status}

`TypecheckReport`は、暗黙の「violationsが空なら成功」だけでなく、`TypecheckStatus::{NotRun, Success, Partial, Failed}`を持ちます。`Partial`は回復済みtyped/MIR payloadを調査用に保持するが一件以上のviolationがある状態、`Failed`はAST欠落やfeature gateによって型検査を完了できない状態です。payloadが存在することと、公開可能であることは同義ではありません。

consumerは`status == Success`だけを見ても不十分です。serializationやadapterの不整合でstatusとviolation一覧が矛盾する可能性を考え、`is_success()`はSuccessかつviolations emptyを要求し、`can_publish_mir()`も同じfail-closed判定を使います。default reportは`NotRun`であり、未実行を成功と誤認できません。

testはASTなし、回復付きviolation、status/payloadを手で矛盾させたcase、正常typed moduleを分けています。diagnosticのseverity表示やfilterを変えても、このstatusは変化しません。型推論を読む際にはsolverが値を作ったかだけでなく、driverが処理を完遂したか、obligationが残ったか、その結果をconsumerが公開してよいかという三段階を区別します。

## 31. `TypecheckMetrics`――何を数え、何を測っていないか

<!-- book-anchor:typeck-metrics-contract -->

TypecheckMetricsはtyped_functions、typed_exprs、constraints_total、constraint_breakdown、unresolved_identifiers、call_sites、binary_expressions、unify_calls、ast_nodes、token_countを持ちます。すべてusize counterで、Defaultは0またはempty IndexMapです。record methodは加算だけを行い、上限、重複排除、時間計測、thread synchronizationを持ちません。

このstructはsolverではありません。`record_constraint("equal")`を呼んでもConstraintを作らず、`record_unify_call`を呼んでもunifyしません。driverがsemantic operationと並べて明示的に更新します。metricsが正しいことは、各call siteが漏れなく対応しているというdisciplineに依存します。

### counterごとの意味

`typed_functions`はfunction loopでrecordされた数で、成功した関数だけとは限りません。`typed_exprs`はinfer_expr_with_stateへ入った回数です。`ast_nodes`も同じprologueで増えるため、現在のcore expression範囲では近い値になりやすいですが、同義とは規定されていません。

`constraints_total`はrecord_constraintを呼んだ回数で、Constraint Vecのlengthと一致することを意図する場面が多いです。しかしrecordとpushが別statementなので、不一致をcompile時に防げません。`constraint_breakdown`はcallerが渡したstring keyごとの内訳で、Constraint enum variant別とは限りません。`literal.array.element`や`function.return.annotation`のように生成理由を表します。

`unresolved_identifiers`は名前解決fallbackで増えます。Unknown Typeの総数ではありません。namespace alias等の正常Unknown、未解決fresh Var、unsupported expression fallbackは数えません。

`call_sites`と`binary_expressions`は対応するExprKindを通った数です。nested callはそれぞれcountされます。`unify_calls`はdriverがrecordした呼び出しの数で、ConstraintSolver内部の再帰unifyを一回一回は数えません。Arrow parameters三つを内部再帰しても、outerのrecordは一回の可能性があります。

`token_count`は名前に反し、infer_exprのprologueが`expr.span.len() as usize`を加えます。V03で見たbyte span長であり、lexer token個数でもUnicode scalar数でもありません。同じsource regionがnested expression spanで重なれば重複加算されます。性能指標としてsource token throughputを計算する時は、この定義を確認します。

```mermaid
flowchart TD
    OP["driver semantic operation"] --> SEM["constraint/unify/lookup"]
    OP --> REC["metrics record_*"]
    REC --> C["usize counters"]
    REC --> B["IndexMap breakdown"]
    C -. "does not drive" .-> SEM
    B -. "does not solve" .-> SEM
```

### global metricsとFunctionStats

FunctionStatsにもtyped_exprs、constraints、unresolved_identifiersがあります。function summaryはlocal stats、TypecheckReport.metricsはrun全体です。module declarations、active patterns、top-level expressionsなどを含む範囲が異なり得ます。同名counterの単純なsum equalityを仕様にしません。

両方を更新するcodeが同じbranchに並ぶため、片方だけ増えるregressionが起きます。testは必要ならglobal reportとfunction summaryの双方をassertします。observability codeもsource completenessの対象です。

### ウォークスルー36――配列のcounter台帳

<!-- walkthrough -->

`fn f() = [1, 2]`を考えます。function loopでtyped_functionsが一つ増えます。array expressionと二つのliteralの計三回infer_exprへ入るため、少なくともtyped_exprs/ast_nodesに三が寄与します。array elementごとにconstraint recordとunify recordが一つずつ行われ、constraints_totalとunify_callsへ二が寄与し、breakdownの`literal.array.element`が2になります。

solver内部では最初のVar/Int bind、二回目のInt/Int比較が行われますが、metricsのunify_callsはdriver call二回です。再帰深度や処理時間はわかりません。深い型で遅い問題をこのcounterだけから診断しません。

### metricsを変更する時

新counterをstructへ足すだけでは足りません。Default、record method、driver call sites、serialization snapshot、telemetry clone、schema consumerを確認します。名前は実測内容に合わせます。token_countのような歴史的差があるなら、renameはschema compatibilityを壊すため、説明または新field追加も選択肢になります。

## 32. telemetry――constraintを可視化し、violationをresolution recordへ投影する

<!-- book-anchor:typeck-telemetry-projection -->

`TraitResolutionTelemetry::from_report`はschema version `3.0.0-alpha`、生成timestamp、optional input全文、function summaries、metrics clone、constraint graph、resolution recordsを作ります。reportを再推論せず、既存の観測値を別schemaへ投影します。

graphはreport.constraintsから、resolutionsはreport.violationsから作ります。この入力源の違いが大切です。constraintがあるからといってresolution recordが必ずできるわけでも、violationがすべてresolutionになるわけでもありません。

```mermaid
flowchart LR
    R["TypecheckReport"] --> F["functions clone"]
    R --> M["metrics clone"]
    R --> C["constraints"]
    C --> G["ConstraintGraphSummary"]
    R --> V["violations"]
    V --> RR["TraitResolutionRecord subset"]
    P["optional DOT path"] --> G
    P --> RR
    F --> T["TraitResolutionTelemetry"]
    M --> T
    G --> T
    RR --> T
```

### graph nodeのdedup

ConstraintGraphBuilderはnodes、edges、`HashMap<String, usize>`のindexを持ちます。Type node keyは`type:{ty.label()}`、capabilityは`cap:{label}`、implementationは`impl:{label}`です。keyがすでに存在するなら同じnode IDを返します。IDはnodesへ初めて追加された順の0-based indexです。

Typeの構造identityではなくDisplay labelでdedupします。別source由来でも同じ`Int`なら1つのnodeになります。substitution適用前の`'t0`と適用後のIntは別nodeです。Type labelの変更はgraph identityにも影響します。HashMap iteration orderではなくconstraint走査順とensure呼び出し順でIDを作るため、同じconstraint順なら安定しやすいです。

### edge

Equalは左右のtype nodeを確保し、IDが異なる場合だけEqual edgeを追加します。`Int = Int`はnodeを1つ作り、self edgeを省略します。HasCapabilityはtypeからcapabilityへ、ImplBoundはtypeからimplementationへ必ずedgeを追加します。同じconstraintが二回あってもedge dedupはしません。

node_countとedge_countはVecのlengthです。export_dotはpath文字列を保存するだけで、telemetry moduleがDOT fileを書き出すわけではありません。GraphPointerも同じpathへの参照を持ちます。fileの存在を保証するfieldではありません。

### ウォークスルー37――graphのdedup

<!-- walkthrough -->

constraintsを`Int=Int`、`Int=Bool`、`Int has iter.array`とします。最初にtype:Int（node ID 0）を作り、self edgeは追加しません。二つ目では既存のInt（ID 0）と新しいBool（ID 1）を使い、Equal edge 0→1を追加します。三つ目では既存のIntとcap:iter.array（ID 2）を使い、Capability edge 0→2を追加します。結果としてnode_countは3、edge_countは2になります。

もし`Int=Bool`を二回入れればedgeは二本になります。graphはsimple set graphではなく、constraint occurrenceをedge列として残す面があります。

### resolution recordの実装範囲

ResolutionState enumにはResolved、StageMismatch、Unresolved、Ambiguous、UnresolvedTypevar、Cyclic、Pendingがあります。しかし`from_violation`が現在生成するのはStageMismatchとIteratorStageMismatchの2つのkindだけで、どちらもresolution_stateはStageMismatchになります。enum variantが存在することと、from_reportがそのstateを作ることは別です。

通常のtype mismatch、unresolved identifier、occurs errorはTraitResolutionRecordになりません。telemetry.resolutionsが空でも型推論に問題がないとは言えません。名前どおりtrait/stage周辺のprojectionで、全violation indexではありません。

StageMismatchはCapabilityMismatch detailがなければNoneで落ちます。iterator mismatchもiterator_stage snapshotがなければrecordを作りません。ViolationKindだけでは十分ではなく、付帯dataが必要です。

### dictionary field

capability mismatchからはkindにcapability、identifier/trait_nameにcapability、reprにrequired/actualを入れます。iteratorからはkindにiterator、optionalなcapability、trait_nameにiterator kind、type_argsにsource、reprにstageを入れます。実行可能なdictionary objectではなく、telemetry用のrecordです。

candidates、pending、generalized_typevarsの各fieldは、現在の生成経路では空です。schemaが将来の解決状態を受ける余地を持っています。readerはemptyを「候補探索を行い候補0件」と解釈せず、current projectionがpopulateしていない可能性を理解します。

### ウォークスルー38――iterator stage violationからrecordへ

<!-- walkthrough -->

driver後段がIteratorStageMismatch violationへsource、kind、required、actual、capabilityのsnapshotを付けたとします。telemetryはtrait_nameを`iterator::{kind}`、type_argsをsource一件、constraintをsource/stage入り文字列、dictionary kindをiteratorにします。spanがあればSpanTelemetryのstart/endへ変換します。

同じviolationがconstraint graphへ自動でedgeを追加するわけではありません。graphはreport.constraintsだけを見ます。iterator stageのresolution recordとgraph pointerは同じtelemetry objectにありますが、生成源は独立しています。

### timestampと再現性

generated_atはformatterのcurrent_timestampをそのまま使います。snapshot testでtelemetry全体を比較すると時刻が変わります。固定clockを注入していないため、testでは該当fieldを除外またはpattern matchするか、schema/version/graphの安定部分をassertします。V05で学んだ出力の非決定fieldと同じ考え方が必要です。

## 33. focused testを読む――一つのassertが保証する範囲

実装を完全に理解するには、source branchとその期待値を固定するtestを往復します。V06のfocused suiteはconstraint solver、HM integration、array literal、inference report、type errorのcore caseです。test名を目次として眺めるのではなく、input、経路、観測点、非保証を四列で読みます。

### `constraint_solver.rs`

`unify_var_with_builtin_updates_substitution`はTypeVariableを作り、VarとIntでsolver.unifyを呼び、substitution.applyの結果がIntになることを確認します。Var branch、bind、entry、applyの最短縦断です。ただしArrow再帰、map chain、merge、solve(constraints)は保証しません。

`unify_occurs_check_returns_error`はVarとそのVarを含むApp等を比較し、Occurs variantを確認します。contains再帰とbind拒否を固定します。indirect chainやmerge経由cycleまで保証するtestではありません。

`unify_mismatch_reports_type_mismatch`は異なるconcrete TypeがMismatchになることを確認します。driver violationのspan/messageではなくsolver error levelです。V05 diagnostic contractまでは到達しません。

### `typeck_hindley_milner.rs`

helperはsourceをparserでModuleへ変換し、TypecheckDriverへ渡します。unit solverより広く、parser AST、env registration、driver、reportを通ります。`hindley_milner_collects_binary_constraints`はbinary inputからconstraints/metricsが得られることを確認します。型が一致したというassertだけでなく、観測recordが残ることを固定します。

`hindley_milner_flags_non_bool_condition`はcondition checkのviolationを確認します。solverがBool substitutionを作るtestではありません。`hindley_milner_constraints_json_roundtrip`はConstraint serialization shapeを通します。解決の正当性とschema roundtripは別の保証です。

`reports_ast_unavailable_when_module_is_absent`はOption None entryを直接確認します。parser failureの全caseを保証しませんが、API fallback contractを固定します。

alias cycle/expansion limit/generic alias testsは、unify前のalias resolverが環境とgeneric argumentsを扱うことを確認します。constructorやnested matchの多数のtestは、単純なsolverでは見えないpattern binding、return carrier、Unknown recoveryのregressionを捕まえます。

### `typeck_array_literal.rs`

`array_literal_infers_slice_types`はsingle、multi、nested arraysのfunction summary return typeを調べます。arrayがSlice variantとして表示され、nested recursionが働くことを確認できます。異種element mismatchは別testが必要で、このtestだけではerror pathを保証しません。

`empty_array_literal_defaults_to_type_variable_slice`はempty arrayがfresh elementを具体化できず、type variable sliceになるcurrent truthを固定します。将来default element Typeを導入すれば意図的に更新すべきtestです。「未完成だから消す」のではなく、language policy変更として扱います。

### `typeck_inference_report.rs`

`typecheck_report_emits_typed_function_summary`はname、param type、return type、counter等のprojectionを確認します。`constraints_store_binary_equal`はreport.constraintsにEqualがあることを確認し、immediate solver stateと記録Vecという両輪のうち後者を固定します。`serializes_typed_module_and_metrics`はserde出力へfieldsが現れることを保証します。

report testは内部TypeのEqだけでなく文字列labelとschemaに依存します。Display変更が意図せず外部snapshotを変えないかを見る場所です。

### `typeck_error.rs`

このfileはeffect/native等の別巻対象を多数含みます。V06では`condition_violation_is_reported_as_json`等、core TypecheckViolation projectionに直接関係するcaseを読みます。全fileが通ることは広いregression signalですが、V06の説明対象を全test名へ拡張しません。

test選定の原則は、volume targetに対してsource branchとobservable contractを少なくとも一つずつ結ぶことです。巨大suiteを一回通したという事実だけで、読者にどの保証が得られたか説明できなければEvidence reviewになりません。

### ウォークスルー39――test failureをphaseへ戻す

<!-- walkthrough -->

empty array testが期待値`['t0]`に対しUnknownを得たとします。まずparserがArray literalを作っているか、array branchがfresh_typeを使っているか、要素0件でunifyがないか、Type::sliceへ未解決Varを渡しているか、finalizationのapplyがVarを保持しているか、Displayが`['t0]`を作っているかを順に見ます。

いきなりconstraint solverのMismatch branchを直す必要はありません。empty arrayではunify自体が呼ばれていないからです。test inputから実行経路を再構成する力が、完全解説の実用的な到達点になります。

### ウォークスルー40――constraint graph testを設計する

<!-- walkthrough -->

Equal(Int,Int)、Equal(Int,Bool)、HasCapability(Int, iter.array)を持つreportを作り、telemetryへ渡します。node/edge count、kind、self-edge省略、dedupをassertします。export_dotへdummy pathを渡してpointer保存も見ますが、file生成はassertしません。timestampは固定比較から除きます。

一つのtestで「graphを作る」と「DOTを書き出す」を混同しません。実装が保証する境界に合わせてassertを置きます。

## 34. 終端間ケーススタディ――多相identityを一行ずつ追う

ここまでの部品を、冒頭のprogramへ戻して一つの台帳にします。実際のdriverはpreludeやpattern validation、typed draft構築も行うため、以下は関係するstateに焦点を絞ったsource-level traceです。概念だけのHM導出ではなく、どのRust objectが変わるかを併記します。

```reml
fn main() = {
    let id = x => x
    let one = id(1)
    let yes = id(true)
    (one, yes)
}
```

### 段階0――module pre-registration

driverはmain bodyを読む前にmodule_envへprelude types/valuesとfunction signatureを登録します。mainに明示parameterがなければ、return側にfresh Typeを含むsignatureを仮登録する可能性があります。solver S0は空であり、TypeVarGen Gはこれ以前のprelude登録でもIDを消費し得ます。したがって、説明上`t0`と呼ぶ変数が実runで必ずしもID0とは限りません。

ここで大切なのは相対identityです。lambda parameterとbody resultが同じIDであり、二つのinstantiateが違うIDであれば十分です。testで表示IDを固定assertする時は、prelude登録順の変更で番号がずれる可能性を考慮します。

### 段階1――function-local env

main loopはmodule_envをcloneしてenv_mainを作ります。FunctionStatsとconstraints_mainは空で、solverとgeneratorはmodule runの共有物です。bodyがBlockなので、infer_blockはさらにenv_main.enter_scopeしたblock_envを作ります。id、one、yesはこのblock_envへ順に追加されます。

```mermaid
flowchart TD
    ME["module_env: prelude + main signature"] --> FE["env_main clone"]
    FE --> BE["block_env, parent=env_main clone"]
    BE --> ID["later: id Scheme"]
    BE --> ONE["later: one Scheme"]
    BE --> YES["later: yes Scheme"]
    S["shared solver"] --> BE
    G["shared TypeVarGen"] --> BE
```

scopeは名前の可視性を決めます。solver/generatorはscope cloneに含まれずInferStateの参照なので、三つのbindingすべてで共有されます。

### 段階2――lambda parameter

`infer_binding_with_value`はvalueがLambdaなので、binding名idを持つFunctionContextを作ってvalueを推論します。lambda_env=block_env.enter_scopeです。parameter xにannotationがないので、G.fresh_typeからα=`Type::Var(a)`を得ます。lambda_envへx:Scheme::simple(α)をbindします。

この時点のschemeはquantifiersが空です。parameterはlambda本体内でmonomorphicでなければなりません。xを二回使えば同じαを共有します。

### 段階3――body identifier

body xの`lookup_source`はlambda_envのcurrent bindingを見つけます。surface metadataはuser-definedです。scheme.instantiateはquantifierが空なのでαのcloneを返します。solver substitutionはまだαのentryを持たないため、applyしてもαのままです。TypedExprDraft::Identifierのtyはαです。

lambda branchはparameter types [α]とbody αからArrow([α], α)を作ります。captureはありません。value resultのTypeもArrow([α], α)です。まだconstraintを追加する必要はありません。同一TypeVariableを構造の二地点へ置くだけで「入力と出力が同じ」を表せます。

### 段階4――bindingのresolveとgeneralize

binding helperはcurrent substitutionをcloneし、value Typeへapplyします。entryがなければ変わりません。annotationはありません。pattern validation後、scheme_for_bindingへvalue AST=Lambdaを渡します。is_non_expansive_exprはtrueです。

generalize_typeは`FV((α)->α)={a}`を得ます。block_envのfree setを計算し、aが外側bindingに現れなければ差集合に残します。IDでsortした後、Scheme::generalizeが空quantifier schemeを作り、driverがquantifiers=[a]を設定します。これをblock_envへid Bindingとしてinsertします。

```text
id.scheme = {
  quantifiers: [a],
  constraints: {},
  ty: (α) -> α
}
```

このtextは概念表示で、actual SerializeはTypeのtagged structureを持ちます。重要なのは、solverへαの答えを入れずscheme binderにしたことです。αは一利用の未知量ではなく、利用ごとに置き換えるtemplate variableになりました。

### 段階5――`id(1)`のcallee

次のbinding oneのvalueはCallです。callee idを推論します。block_env.lookup_sourceでschemeを得ます。instantiateはquantifier aに対しGからfresh bを払い出し、local Substitution `{a→β}`をscheme.tyへapplyして`(β)->β`を返します。local substitutionはinstantiate functionを出ると捨てられ、global solverとは別です。

この区別を強調しておきます。scheme instantiateのSubstitutionは「binderをfresh名へrenameする」ためのlocal map、ConstraintSolverのSubstitutionは「利用中の未知量を具体Typeへ解く」global run stateです。同じstructを使いますが、lifetimeと役割が違います。

### 段階6――argumentとcall Arrow

literal 1はIntです。call result用のfresh γを作ります。callはcallee Type `(β)->β`とexpected Arrow `(Int)->γ`を関係付けます。Constraint VecへEqualをrecordし、unify_with_spanを呼びます。

Arrow unifyのparameter比較でβとIntをbindし、Sへ`b→Int`が入ります。result比較では、左βへS.applyしてInt、右γはVarなので、`c→Int`または向きに応じたentryが入ります。call TypeへSをapplyするとIntになります。

Constraint Vecにはpush時のArrowが残ります。SとVecの役割が異なるため、後からgraphにはβ/γ labelが出てもtyped callはIntになり得ます。

### 段階7――oneのscheme

value Callはexpansiveでannotationがないため、scheme_for_bindingはScheme::simple(Int)になります。Intにはfree Varがないためgeneralizeしても見かけは同じですが、branchはsimpleです。block_envへone:Intをbindします。metricsはcall site、literal、constraint、unifyを増やします。

### 段階8――`id(true)`

id lookupは元のschemeをもう一度instantiateします。aを新しいfresh dへ置換し、`(δ)->δ`を得ます。bは再利用しません。literal trueはBool、call resultはfresh εです。Arrow unifyで`d→Bool`とresult関係をSへ入れます。既存の`b→Int`とは衝突しません。yesのTypeはBoolとなり、expansive callなのでsimple schemeです。

もしid bindingを誤ってsimple schemeにしていたら、最初のlookupは元のaをそのまま返して`a→Int`となり、二回目のlookupもaを返すため、BoolとのunifyでInt/Bool mismatchになります。polymorphism regressionは二型利用testで初めて見えます。id(1)一回だけではsimpleとgeneralizedの差を検出できません。

### 段階9――tuple tail

last expression `(one, yes)`はTuple literalです。oneのlookupはsimple Int、yesはsimple Boolです。各Typeへcurrent Sをapplyしてもconcreteのままです。Type::app("Tuple", [Int,Bool])を作ります。block最後のexpressionなのでtyped statementsから除いてtailへ保存し、block resultはTuple<Int,Bool>となります。

function return annotationがなければbody resultがmain returnへ使われます。pre-registered main signatureとの整合やsummary構築を通り、final substitutionをcloneしてtyped treeをfinalizeします。

### 段階10――finalizationとreport

lambda draftにはまだaが残っている可能性があります。ただしaはscheme binderであり、binding valueそのもののtyped expressionをどの時点のsubstitutionでfinalizeするかによって表示が残り得ます。利用側b/dはSでInt/Boolへ解けます。one call、yes call、tuple tailの子を再帰finalizeしlabel化します。

report.functionsにはmain summary、constraintsにはcall由来Equal等、metricsにはcounts、typed_moduleにはfinal tree、violationsは空であることを期待します。telemetryを作ればconstraint labelsからgraphができますが、polymorphic scheme自体のquantifier一覧をgraphが完全に表すわけではありません。

### 台帳

| 時点 | envへ追加 | fresh | solver substitution | 主な型 |
|---|---|---|---|---|
| lambda parameter | x:simple α | α | 空 | `(α)->α` |
| id binding | id:forall α | なし | 空 | scheme `(α)->α` |
| id(1) instantiate | なし | β, γ | β→Int, γ→Int相当 | call Int |
| one binding | one:simple Int | なし | 継続 | Int |
| id(true) instantiate | なし | δ, ε | δ→Bool, ε→Bool相当 | call Bool |
| yes binding | yes:simple Bool | なし | 継続 | Bool |
| tuple | なし | なし | 継続 | Tuple<Int,Bool> |

表は理解の圧縮であり、本文の代替ではありません。なぜfreshが必要か、どのsubstitutionがlocalか、constraint Vecが何を保存するかを本文で説明した上で使います。

### 失敗変種A――annotation mismatchを挿入する

`let one: Bool = id(1)`に変えます。id(1)自体はIntまで解けますが、binding annotationのBoolとresolved Intをunify_with_spanで単一化するとMismatchになります。final_tyはannotation側のBoolを基準にし、one:Boolで処理を継続します。tupleはBool/Boolになり得ますが、reportにはviolationがあります。

この変種は「error後もtyped treeの構築を継続する」policyを示しています。最終return typeだけを見ると誤ったsourceが正しいように見えるため、compiler pipelineのgateはviolationsを必ず確認します。

### 失敗変種B――identityをself applicationにする

`let id = x => x(x)`へ変えます。xの型がαであり、call shapeからαをArrow(α,β)へbindしようとするためoccurs checkに失敗します。unify_with_spanがviolationを作り、body draftとlambda draftはUnknown/freshを含んだまま残り得ます。generalizationへ進む際にも、env free setとpartial substitutionが影響します。

このcaseをdebugする際、原因はSchemeの量化ではありません。失敗はbinding schemeを作る前のlambda body callで起きます。phase順を知っていれば調査範囲を狭められます。

### 失敗変種C――idをmutableにする

`var id = x => x`の場合は、mutable flagとvalue restriction policyが働きます。annotationなしのVarに対してviolationが出る経路があり、bindingがgeneralizedになるかsimpleになるかはcaller/helperのcurrent条件を確認します。理論的期待だけで断言せず、`infer_binding_with_value`と`scheme_for_binding`、should_report helperを合わせてtestします。

### ウォークスルー41――二回利用testの最小assert

<!-- walkthrough -->

上記programをparse/typecheckし、violationsにtype mismatchがないこと、oneのtyped TypeがInt、yesがBool、mainのreturnがTuple<Int,Bool>相当であることをassertします。さらにconstraintsがnonemptyであること、およびunify_callsが0でないことも確認します。

TypeVariableの具体的な番号はassertしません。scheme internalをpublic reportから直接参照できない場合は、異なる二通りの利用が成功するというobservable behaviorによって汎化/instantiate契約を確認します。このtestは単一利用の検証より強力です。

## 35. 変更レシピ――新しい型・式・bindingを安全に追加する

完全解説の最後は、読者がsourceへ変更を加える際の手順で締めくくります。以下は機械的なchecklistではなく、なぜ各地点の変更が必要かをdata flowと結び付けたrecipeです。

### recipe A――新しい`Type` variantを追加する

例として固定長配列`FixedArray { element, length }`を専用variantとして追加すると仮定します。最初にrepresentation上の意味を決めます。具体的には、lengthを型等価性に含めるか、const expressionか数値か、Slice/Arrayとのcoercionはあるか、serializer tagとDisplayをどうするかといった点です。

次に`types.rs`でTypeKind、Type enum、constructor helper、kind、contains_variable、free variable collector、Displayを更新します。elementへ再帰しつつlengthは保持します。ただしこれだけでは不十分であり、Substitution::applyにelementへ適用するbranchを、ConstraintSolver::unifyにlengthの一致確認とelementへの再帰を行うbranchを追加します。occurs checkはcontainsの更新に依存します。

iterator sourceにできるなら、solve_iteratorへFixedArray branchとkind/profile方針を追加します。TypeEnv自体はvariantを知らなくても保存できますが、annotation parser/driverのtype conversion、alias expansion、literal/index inference、pattern array element helper、typed/MIR label normalizationへ変更が波及します。

telemetry graphはDisplay labelを使うため期待snapshotが変わります。testはconstruction/display、free vars、substitution、unify success/mismatch/occurs、literalまたはannotation integration、serializationを層別に追加します。

```mermaid
flowchart TD
    NV["new Type variant"] --> T["types: kind/construct/display"]
    NV --> R["recursion: contains/FV/apply"]
    NV --> U["unify semantics"]
    NV --> P["parser annotation / driver inference"]
    NV --> I["iterator/pattern helpers if relevant"]
    NV --> O["typed labels / telemetry / schemas"]
    NV --> X["unit + integration tests"]
```

match exhaustivenessをcompilerが教えてくれる箇所もありますが、wildcard `_` branchや別moduleのhelperでは漏れが生じ得ます。`rg 'Type::' compiler/analysis/src/typeck`でmatch siteを列挙し、semantic categoryごとに判断します。すべてへ同じ処理をcopyするのではなく、そのcomponentが型構造を再帰的に処理すべきかを考えます。

### recipe B――新しいexpression inference branchを追加する

新しいExprKind `Coalesce { left, right }`を仮定します。parser/ASTはV04の範囲ですが、type checkerではまずresult ruleを決めます。左右同型を要求するのか、Option<T>とTからTを返すのか、Unknown recoveryやcontrol-flow effectはどうするかといった点です。

`infer_expr_with_state`のbranchで子を同じstateのまま再帰処理し、dict_ref_idsをmergeします。必要なfresh Typeをgeneratorから作り、Constraint::equalをrecordしてstats/metricsを更新したうえで、unify_with_spanへ意味のあるexpected/actual順とspanを渡します。最後にresult Typeへcurrent substitutionを適用します。

TypedExprKindDraftへvariantを追加するなら、finalize_typed_exprで子を再帰処理し、typed semanticsとMIR loweringも更新します。`collect_experimental_effect_syntax`やcapture/local binding walkerなど、ExprKindを再帰走査する別passにもbranchが必要になります。type branchだけでcompileが通っても、analysis walkerのwildcardで子を見落とし得ます。

metrics keyは既存と意味を揃え、call/binary等の専用counterが必要かを決めます。testはhappy pathだけでなく、左右mismatch、Unknown child、nested lambda expected type、block tail、serializationを検討します。

### recipe C――新しいbuiltin valueを環境へ追加する

個別のstdlib registryは別巻の範囲ですが、型推論側の契約はここで示せます。value名に対してSchemeを作り、どのsurface metadataで登録するかを決めます。generic functionならTypeVarを量化したSchemeにします。単に`Type::arrow`へfresh Varを入れてsimple schemeで登録すると、利用箇所の間で同じVarを共有してしまい、意図せずmonomorphicになります。

owner namespace、canonical name、role、visibilityを設定します。Public/Imported/Prelude/Internalの選択は`lookup_source`の結果へ直結します。alias名とcanonical名を複数登録するなら、それぞれのscheme quantifier identityがどうなるかを考えます。Schemeのcloneはquantifier IDもcloneしますが、lookupごとにinstantiateするため正しくfresh化できます。

module initializationの適用順とfunction pre-registrationのcollisionも確認します。同名のuser bindingがcurrent scopeでshadowできるのか、imported rebinding violationが必要かといった点です。testではenv.lookupだけでなく実際のReml sourceをTypecheckDriverに通し、visible/internal/importedのケースを分けて確認します。

### recipe D――constraintを追加する

Equal以外のHasCapability/ImplBoundを新branchでrecordする場合、current ConstraintSolver::solveがそれを解かないことを前提にします。実際のvalidation/dictionary resolutionをどのcomponentが行うか明示します。constraintをpushしただけでfeatureが実装済みとはなりません。

metrics breakdown、telemetry graph node/edge、used_impls、dict refsへのprojectionを確認します。また、HasCapabilityのcontextはdefault constructorでよいか、それともcurrent StageContextから作るべきかを判断します。SpanがConstraintに含まれていないため、violation生成側へsource spanを別途運びます。

もしsolveを本当にbatch solverへ拡張するなら、driverのimmediate unifyを棚卸しします。Equalを二重解決してもidempotentなcaseばかりではなく、partial stateやmetrics countが変わります。API移行計画とtestを先に作ります。

### recipe E――Substitutionをtransitive applyへ変える

一見単純にVar branchを`self.get(v).map(|t| self.apply(t))`へ変えられますが、外部のFromやmergeでcycleを作れるため無限再帰対策が必要です。visited TypeVariable setを持つ、normalization時にcycleをrejectする、Substitutionのconstructionをprivate化するなどの選択肢があります。

既存unifyがVar chainの向きに依存していた挙動、Display、finalization、scheme instantiateのlocal mapへの影響を確認し、performanceも測定します。また、`'t0→'t1, 't1→Int`のunit test、直接/間接cycle test、深いchain、Arrow/App内、merge overwriteのtestを追加します。

transitive applyは型の意味を自然にしますが、error messageで途中のVarが見えなくなるなどの観測差も生じます。telemetry snapshotとdiagnosticのexpected/actualを更新するかどうかを判断します。

### recipe F――generalizationを理論式へ近づける

TypeEnv::free_type_variablesがscheme.quantifiersを差し引かないcurrent truthを変更するなら、各Bindingについて`FV(scheme.ty) ∪ FV(constraints) - quantifiers`を計算します。quantifier IDとconstraint Typeの関係をtestし、nested parent scopeでも同じ計算を再帰的に行います。

Scheme::generalizeへ責務を移す場合は、env free setまたは候補Vecをどう渡すかAPIを決めます。method名と実装を一致させる一方で、driverの二段階設定を削除し忘れないようにします。doc testsも現在「quantifiers empty」を期待しているため、更新が必要です。

regression testにはidentity一個だけでなく、outer envに捕まったVar、二つのnested scheme、constraint付きscheme、mutable/expansive value、annotationありのケースを含めます。汎化しすぎるbugは単純なhappy pathでは見えにくいです。

### recipe G――error recoveryを変える

UnknownをVarのようにunify可能にする、mismatch後のfinal_tyをvalue側にする、partial solver stateをrollbackするといった変更は、個別のbranch修正に見えてもreport全体へ波及します。cascade数、typed treeの利用可能性、function summary、MIR生成、IDE diagnosticを比較します。

rollbackを導入するなら、unify前にcloneしたsubstitutionを成功時にcommitします。Arrow後半のfailureで前半のentryを残すcurrent testや期待値を更新します。Unknownをwildcard化するなら、Builtin equality branchだけでなく、check_bool_condition、types_compatible、pattern recovery、telemetry labelも考慮します。

recovery policyは「正しい型」を作るだけでなく「一つのroot errorから何件の派生errorを見せるか」を決めます。V05のdiagnostic consumerまで通したUX testが必要になります。

## 36. デバッグ手帳――症状から見るべきsourceへ戻る

### 症状1――多相関数の二回目だけmismatchする

最初にbinding valueがnon-expansiveと分類されるかを見ます。次にgeneralize_typeのquantifiers、env free set、Scheme fieldを確認します。さらに、identifier branchがlookup_source後にinstantiateを呼ぶか、quantifierが空になっていないかも確認します。二回のfresh IDが異なるかをtraceします。

solverを最初に疑うのは早計です。一回目が成功し、二回目だけ固定されるなら、Scheme::simpleになったかinstantiateを迂回した可能性が高いです。testはIntとBoolでの二回の利用を最小fixtureにします。

### 症状2――constraint graphにはedgeがあるのにTypeが未解決

Constraintをpushした地点でunify_with_spanも呼んでいるかを見ます。`solve(&constraints)`が処理してくれるという仮定は捨てます。metrics.unify_callsも確認します。0ならrecordだけを行っている可能性が高いです。

unify済みならsubstitution entry、apply chain、finalizationを追います。graphはpush時のTypeを使うので、graph上にVarが残ること自体は、final Typeが未解決であることを意味しません。

### 症状3――typed outputに`'tN`が残る

そのVarに対するconstraintが一つもない正常なambiguityか、empty arrayかを確認します。次にS.get(var)、chain、visited guard、finalizeを通過しているかを調べます。scheme quantifierとして残るべきTypeをvalue Typeと混同しません。

未解決をerrorにするlanguage policyなら、final substitution後にfree Varをscanしてviolationを作るpassが必要になります。DisplayでUnknownへ隠すだけでは原因を解決しません。

### 症状4――同じ名前がenvにあるのにunresolvedになる

driverはlookupではなくlookup_sourceを使います。Bindingに対応するSurfaceMetadataがあるか、visibilityがInternal/Importedになっていないか、namespaceのimport/alias targetが登録されているかを確認します。inner scopeでのshadowingや、renderしたModulePath keyも見ます。

unitのenv.lookup testとsource integration testを分けます。前者が成功し後者が失敗するなら、原因をsurface layerへ絞れます。

### 症状5――alias型同士がmismatchする

まず、unifyを直接呼んでいるか、unify_with_spanを通しているかを確認します。solver単体はaliasを知りません。TypeEnvへTypeDeclBindingが登録済みか、kindがAliasであるか、body、generic arity、cycle resolverを確認します。annotation変換がApp constructorをどのnameで作ったかも見ます。

alias展開後のTypeを一時的にtraceし、expected/actualを比較します。DisplayだけでなくType structureをDebug表示すると、constructorやargumentsの差を見つけやすいです。

### 症状6――一つのmismatch後に後続型が変わる

unifyはtransactionではなく、partial substitutionを残します。Arrow/Appのどの子まで成功したかを見ます。同じshared solverを後続functionも使うことを確認します。error前後でsubstitutionのcloneを比較します。

修正前にcurrent recoveryをtestで固定します。単にsolverをresetすると、pre-registered signatureとの関係や前の正常なconstraintも失います。

### 症状7――metrics countとconstraint lengthが合わない

record_constraintとconstraints.pushが隣接しているか、間にearly returnやcontinueが入っていないかを確認します。solver内部の再帰回数とdriverのunify_callsを比較していないかも確認します。また、module/functionのlocal Vecをall_constraintsへappendし忘れていないかも見ます。

metricの定義を再確認します。token_countはbyte span lengthで、lexer token countとの不一致はcurrent仕様です。

### 症状8――iteratorとして認識するがunifyしない

solve_iteratorとConstraintSolverのmatch表は別です。Slice AppはiteratorとしてはArrayLikeになりますが、Slice variantとのcore unify特例はありません。必要なのがiteration semanticsかrepresentation compatibilityかを決めます。安易に両方へ同じbranchを足しません。

### 症状9――telemetry resolutionが空なのにviolationがある

from_violationが受けるkindはStageMismatchとIteratorStageMismatchだけです。通常のTypeMismatchなどは対象外です。対象kindであっても、capability_mismatch/iterator_stageのdetailがなければfilter_mapで落ちます。graphもconstraints由来なので、violations全件の可視化ではありません。

### 症状10――global configを変更できない

先に`config()`が呼ばれてOnceCellへdefaultが入っていないかを確認します。install_configは一回だけです。並列testでglobal stateを共有していないかも確認します。可能なら、infer_moduleへconfigを明示的に渡すtestにします。global reset APIはcurrent sourceにありません。

## 37. source読解の演習

演習は暗記確認ではなく、変更の影響を自力で辿るために置きます。回答の要点も示しますが、まずsourceを開いて根拠行を探してほしいです。

### 演習1――Var chain

Substitutionへa→b、b→Array<c>、c→Intをinsertし、a、List<a>、Arrow(a,c)へapplyした一回目の結果を書いてください。また、各結果が推移的に終端まで進むことと、cycle時にvisited guardが停止させることを説明してください。

要点はVar branchの一lookupと、container branchの子ごとの一lookupです。繰り返しapplyした時の変化も比較します。

### 演習2――量化候補

envにsimple scheme x:aと、quantified scheme id:forall b.(b→b)があり、新しいTypeが(a,c)→bだとします。current TypeEnv::free_type_variablesとgeneralize_typeは何を候補にするでしょうか。教科書的なFV(Γ)との違いを示してください。

要点はenv collectorがquantifier bを差し引かないcurrent truthです。aとbがenv setに入り、cだけが候補になり得ます。

### 演習3――Array/Sliceの行列

Array<Int> App、Slice<Int> App、Slice variant [Int]の三つについて、core unifyの成功可否とsolve_iteratorの成功可否を3×3の表にまとめてください。対角とArray/Slice特例、Slice Appの差をsource branchで確認してください。

### 演習4――partial mutation

`(a, Bool)->c`と`(Int, Str)->Unit`をunifyした後のerrorとsubstitutionを予想してください。resultのc/Unit比較へ到達するでしょうか。transactionでない意味を説明してください。

第一parameterでa→Intとなり、第二parameterでMismatchが起きるため、resultへは到達しません。cは未束縛です。

### 演習5――新しいliteral

Duration literalを追加するとします。BuiltinType::Durationにする案とApp Durationにする案を比較し、types、solver、annotation、Display、serialization、stdlib surface、testの変更点を列挙してください。暗黙にIntとunifyさせるかどうかも明示してください。

### 演習6――graphの順序

Equal(Bool,Int)とEqual(Int,Bool)で、node IDとedge方向はどう変わり得るでしょうか。型等価性が対称でも、telemetry edgeがordered fieldsを保つ意味を考えてください。

### 演習7――Unknown recovery

未解決identifierをfresh Varへ変えた場合、`missing + 1`のtyped Typeとviolationsがどう変わるか予想してください。根本の未解決violationは残るとして、派生mismatch数と見かけの型確定を比較してください。

### 演習8――scheme obligations

Schemeに`Show a`がありquantifier aをinstantiateする時、現行APIが型本体とstructured obligationへ同じsubstitutionを適用することを確認してください。direct call、未使用where付き関数、関数値alias、returnの四経路で、caller検証が欠落しないことを確かめるtestを設計してください。

### 演習9――metric rename

token_countをspan_bytes_visitedへrenameする場合のschema compatibility案を三つ挙げてください。即時rename、deprecated aliasの二重出力、新field追加のtrade-offを考えます。

### 演習10――expected lambda

mapの第一引数からelement Typeが決まらないempty arrayの場合、expected lambda parameterにはどのVarが流れるでしょうか。lambda bodyがそのVarをIntへ決めた時、array側へ戻るかどうかをconstraint/substitution identityで追ってください。

## 38. 保証すること、保証しないこと

この巻を読み終えた時、current implementationについて次を保証として説明できます。

- TypeVariableはu32 identityを持ち、通常runでgeneratorが順にfresh化する。
- Typeは六variantの再帰木で、free variable、contains、Displayを持つ。
- solver.unifyはVar/Builtin/Arrow/App/Slice/RefとArray/Slice特例を処理し、occurs checkを行う。
- driverはconstraintを観測用に記録し、多くの地点で即時unifyする。
- Scheme instantiateは量化変数を利用ごとにfresh Typeへ置換する。
- TypeEnvはlexical parent chainとsurface visibilityを持つ。
- binding generalizationはenvとの差集合とnon-expansive/value restriction policyを通る。
- typed draftはfinalizationでsubstitutionが適用され、String labelを持つtyped nodeになる。
- metricsとtelemetryは観測projectionで、型を解かない。

一方、次を保証してはいけません。

- `solve(constraints)`がconstraint列を解くこと。
- Scheme::generalize単体がfree variablesを量化すること。
- Substitution::apply一回がVar chainの固定点まで進むこと。
- mergeが数学的substitution compositionであること。
- unify failureがsolver stateをrollbackすること。
- Unknownが任意Typeと一致するwildcardであること。
- TypeEnv::free_type_variablesがquantifierを除いた教科書どおりのFV(Γ)であること。
- iterator resolverとcore unifyが同じ型互換表を持つこと。
- telemetry resolutionsが全violationまたは全trait stateを列挙すること。
- export_dot pathがfile生成済みを意味すること。
- token_countがlexer token数であること。

この「非保証」を書くのは実装を貶すためではありません。extension authorが存在しない性質へ依存せず、改善を提案する時に変更範囲を正しく見積もるためです。

## 39. 用語を本文へ戻す小辞典

本巻では専門用語を出現地点で説明してきました。最後に相互参照用として短くまとめます。

**型変数（type variable）**は、推論中にまだ具体化されていない型のidentityです。Reml実装ではTypeVariable IDをType::Varへ包みます。Unknown sentinelとは違いsubstitutionへbindできます。

**自由型変数（free type variable）**は、対象の型構造に現れ、外側のbinderで固定されていない変数です。Type単体methodは出現Varを集めます。Schemeや環境ではquantifierをどう除くかが別問題になります。

**型スキーム（type scheme）**は、量化変数、付帯制約、本体Typeをまとめ、同じbindingを複数の型で安全に利用するための雛形です。

**量化（quantification）**は、ある型変数を「このschemeの利用ごとにfresh化してよい」とbinderへ登録することです。表示上`forall`と考えると理解しやすいですが、Scheme structはquantifiers Vecで表します。

**汎化（generalization）**は、Typeのfree variablesから環境に固定されたものを除き、残りをschemeのquantifiersにする操作です。current codeではdriver helperが実計算を担います。

**具体化／instantiate**は、schemeのquantifierを新しいTypeVariableへ置換して一利用分のTypeを作る操作です。concrete Builtinへ即座に変えるという意味ではありません。fresh Varを作る段階です。

**単一化（unification）**は、二つのTypeが同じになるようTypeVariableへの代入を見つける操作です。constructorやarityが合わなければMismatch、自己包含ならOccursになります。

**代入（substitution）**は、TypeVariableからTypeへのmapです。AST variable bindingではありません。Type treeへapplyして推論結果を反映します。

**occurs check**は、変数aをa自身を含むTypeへbindしないための検査です。無限型や循環代入を防ぎます。

**制約（constraint）**は、型間または型とcapability/implementation間の関係を表すrecordです。current Remlではrecord Vecと実解決操作が分離しています。

**環境（type environment）**は、source nameをSchemeや型宣言、constructorへ対応付けるlexical contextです。scope parentとsurface visibilityを含みます。

**value restriction**は、評価を伴うexpansive expressionやmutable bindingを無条件に多相化しない規則です。実装ではAST kind分類とannotationの有無がscheme選択へ影響します。

**typed draft**は、推論中のType構造を保持する暫定typed treeです。final substitutionをまだ全体へ反映していない可能性があります。

**finalization**は、draft rootと子へsubstitutionを再帰適用し、外部typed nodeへ変換する境界です。

**telemetry projection**は、reportのconstraints/violations/metricsを観測用schemaへ写す処理です。solverの追加実行ではありません。

## 40. 結び――型推論を「式から変化する状態」として読む

Remlの型推論は、巨大な`driver.rs`のmatch一覧ではありません。式を読むたび、環境からschemeを取り出し、必要ならfresh Typeを作り、関係をConstraintへ記録し、solverへ即時unifyを依頼し、substitutionを次の式へ持ち越す状態変化です。scopeへ入れば名前環境は分かれますが、solverとgeneratorは共有されます。最後にdraft treeへ代入を適用し、reportとobservabilityへ投影します。

identity関数の一例だけでも、TypeVariable、Arrow、Scheme、free variable差集合、instantiate、call Arrow unify、value restriction、block scope、finalizationが接続します。どれか一つを「型の定義一覧」として孤立させると、多相利用がなぜ成功するか説明できません。

sourceを変更する時は、三つの問いを持つとよいです。第一に、その情報はType構造、Scheme binder、Env binding、Constraint record、Substitution solutionのどこへ置くべきかです。第二に、生成、解決、finalization、diagnostic、telemetryのどの時点で観測されるかです。第三に、失敗してもpartial treeを続けるのか、どのspanとviolationで利用者へ返すかです。

V07では、V06で境界だけ見たHasCapability、ImplBound、stage、effect row、trait/impl dictionaryを開きます。そこで扱うpolicyも、core TypeとConstraintの上に載ります。V06の区別――recordとsolve、UnknownとVar、schemeとType、lexical envとshared solver――を保てば、機能が増えてもsourceの読書経路を失いません。

# 付録A　九つの対象ファイルを読む順序

この付録は本文の要約ではなく、実際にeditorでsourceを開く時のnavigation guideです。巨大なdriverから入るより、小さな表現層を先に固定し、driver内でそれがどう使われるかを照合します。

## A.1 `types.rs`――再帰操作の対称性を探す

最初にTypeVariableとTypeVarGenを読みます。IDの型、Copy/Eq/Hash、Display、wrapping_addを確認します。次にTypeKindとType enumを横に並べ、variantが一対一かを見ます。constructor helperは所有形を簡潔にする一方で、validationはしないことを確認します。

その後、`kind`、`contains_variable`、`free_type_variables`、Displayをvariantごとの表にします。ここで一つのbranchを読むたび、同じvariantが他の再帰methodにあるか照合します。たとえばRefならcontainsはtargetへ降り、free collectorもtargetへ降り、Displayはmutableを保持します。この対称性が新variant reviewの基準になります。

最後にBuiltinTypeを読みます。Unknownが末尾variantであることより、as_strとunifyのBuiltin equalityへどう届くかを意識します。CapabilityContextはConstraint::HasCapabilityのdefault contextとしてのみ境界を押さえ、stage policyはV07へ送ります。

### 読解メモの例

| Type variant | 再帰する子 | 保存する非型情報 | unify条件 |
|---|---|---|---|
| Var | なし | TypeVariable ID | bind/identity/occurs |
| Builtin | なし | BuiltinType | enum equality |
| Arrow | params, result | arity/order | arity同一、全子 |
| App | arguments | constructor | name/arity同一、全子 |
| Slice | element | なし | element、Array特例 |
| Ref | target | mutable | mutable同一、target |

この表を先に作ると、constraint.rsのmatchを単なるcode量として見るのではなく、Type contractの実装として比較できます。

## A.2 `scheme.rs`――短いファイルほど名前を疑う

Schemeは短いものの、本巻で最も誤読しやすいです。`simple`と`generalize`の違いをquantifierとvalue restrictionから読み、型本体だけでなくstructured trait obligationsも同じbinder scopeに属することを確認します。

次にinstantiateのsubstitution構築と戻り値を読みます。quantifierをfresh化した同じsubstitutionがtypeとobligationのtrait引数・targetへ適用されます。利用側は戻ったobligationを捨てず、direct call、関数値、alias、return、closure captureの各境界でcaller requirementとして検証します。その後driverの`generalize_type`とtrait solverへjumpし、binder生成とobligation解決の責務を分けて読みます。

## A.3 `constraint.rs`――record、map、state machineを分離する

上からConstraint enum、Substitution、ConstraintSolverの三層に分けます。Constraint constructorがdataを作るだけでsolverへ触れないことを見ます。Substitutionはentriesのvisibility、applyのVar branch、mergeを重点的に読みます。

unifyでは、match armを上からdecision treeとして描きます。各armで、substitutionを更新するか、子へ再帰するか、ただOkを返すか、errorを返すかを色分けするとよいです。Array/Slice branchが、App一般branchの後、Slice一般branchの前にある位置も記録します。

bind_variableでは、identity check→contains→insertの順です。solveでは引数名のunderscoreとcloneだけを確認します。file headerの「簡易的なunify」「現段階」の注記を、実際のbodyで裏付けます。

## A.4 `constraint/iterator.rs`――同じsolveという語を別契約として読む

`solve_iterator`はConstraintSolver::solveとsignatureもstateも違います。Type referenceからOption<IteratorDictInfo>へのpure classificationです。match guardのconstructor/arityを一覧化し、elementがどのargumentかを見ます。

次にIteratorKindのprivate helper三つ、capability_label、default_requirement、default_actualを横断します。ArrayLikeだけExact stable、他はAtLeast betaという差を確認します。Customはprofileを作れるものの、solve_iteratorのfallbackにはなりません。data typeの表現可能性とresolverの到達可能性を分ける好例です。

## A.5 `env.rs`――巨大なpolicy fileからTypeEnv区間を切り出す

env.rsにはStageContext、Recover、dual-write等もあり、全体が長いです。V06ではTypecheckConfig/OnceCellの入口を読んだ後、Binding付近へjumpし、TypeEnv実装区間を切り出します。`rg '^pub struct TypeEnv|^impl TypeEnv|enter_scope|lookup_source|free_type_variables'`が役立ちます。

table fieldを値、surface、import、type decl、constructor、parentへ分類します。insert系がどのmetadataも同時更新するか、lookup系がparentへ再帰するかを確認します。enter_scopeでself.cloneするownership形は性能とsemanticの両面で記録します。

最後に、free_type_variablesがscheme.quantifiersを参照していないことを確認します。method名だけをノートへ写さず、loop bodyを読みます。

## A.6 `driver.rs`――入口から小さな縦断を選ぶ

20,000行級のfileを上からすべて読むのは効率が悪いです。まず`infer_module`、`infer_module_from_ast`の初期化と最終TypecheckReport constructorを対にして読みます。どのaccumulatorがどこで作られ、どこへ返るかを線で結びます。

次にInferState、infer_expr_with_state prologue、関心のあるExprKind branch一つ、unify_with_span、finalize_typed_exprを縦断します。array literalならfresh element→constraint record→unify→Slice result→final applyという一本道になります。

その後binding縦断としてinfer_binding_with_value→scheme_for_binding→generalize_type→bind_pattern_to_envを読みます。call縦断としてCall branch→expected lambda helper→unify_with_spanを読みます。一回に全ExprKindを網羅しようとしません。

### navigation anchor

- entry: `impl TypecheckDriver`。
- state: `struct InferState`。
- main dispatcher: `fn infer_expr_with_state`。
- diagnostic bridge: `fn unify_with_span`。
- binding: `fn infer_binding_with_value`。
- finalization: `fn finalize_typed_expr`。
- polymorphism: `fn generalize_type`, `fn scheme_for_binding`。

このanchor列は本の目次ではなく、source上のcall graphを再構成するための開始点です。

## A.7 `metrics.rs`――record siteまで往復する

structとrecord methodを読んだだけではcounter semanticsは決まりません。各method名をdriverでrgし、どのbranch、どの単位で呼ばれるかを見ます。特にrecord_unify_callがsolver内部でなくdriver callerにあること、record_token_countへspan.lenが渡ることを確認します。

新counter reviewではdefinition fileとcall sitesのdiffを同時に見ます。metrics.rsだけの変更なら常に0のfieldを追加した可能性があります。

## A.8 `telemetry.rs`――二つの入力源を別々に追う

from_reportでgraphとresolutionsの生成行を分けて印を付けます。graph側はConstraintGraphBuilder::register、resolution側はTraitResolutionRecord::from_violationへ進みます。両者が最後に同じstructへ収まるだけで、互いを入力にはしません。

ensure_nodeのkeyを読み、label identityとID割当を理解します。resolution enum一覧を見たら必ずfrom_violation matchへ戻り、current到達variantを確認します。schema capacityと実装coverageを混同しません。

## A.9 `mod.rs`――公開面を最後に確認する

mod.rsは内部moduleのvisibilityとpub useを定義します。driver自体はprivate moduleですが、TypecheckDriver/Report等はre-exportされます。metrics moduleもprivateですが、TypecheckMetricsはre-exportされます。types/env/constraint/telemetryはpub modでもあります。

新APIを追加する時、実装をpubにしただけでcrate利用者から届くとは限りません。mod.rsでのre-export、doc path、integration testのimportを確認します。逆に、内部helperを安易に公開すると将来変更できる境界を狭めます。

# 付録B　不変条件と破れ方の台帳

「不変条件」は型理論上の理想ではなく、current codeが各操作の前後で保とうとする関係です。破れた時の症状まで対にします。

## B.1 freshness invariant

同じTypeVarGenから現実的なrun内に連続して得るTypeVariableは、それぞれ異なるIDを持ちます。scheme instantiateの異なる呼び出しは異なるfresh variableを使います。破れると、多相bindingの利用が互いに型を固定します。

counter wrappingによる理論上の衝突は保証対象外です。generatorをcloneして二系統で使えば同じcounterから同じIDを払い出す可能性があります。current driverは一つをmutable borrowして進めるため、通常はこれを避けています。新並列推論でgenerator cloneを配るなら、ID space分割やatomic allocatorが必要になります。

## B.2 structural recursion invariant

Typeの子にあるVarへ、contains/FV/apply/finalizeが到達します。破れると、occurs漏れ、量化漏れ、未置換Var、古いtyped labelが生じます。新variant追加で最も典型的なregressionです。

compilerのexhaustive matchが検出するのは、wildcardなしの箇所だけです。`_ =>`を持つhelperはsilentに新variantをUnknown扱いする可能性があります。rgとtestが必要です。

## B.3 substitution domain invariant

ConstraintSolverの通常のbind経路では、同じVar自身へのentryを作らず、直接自己包含するTypeもentryにしません。これが破れると、applyの循環や無限表示を招きます。ただし、Substitutionのpublicなinsert/merge/Fromはこのvalidationを強制しないため、solver stateに限った保証です。

## B.4 scheme freshness invariant

quantified Varはinstantiate後のTypeに元のIDのまま残らず、同じquantifierの全出現が同じfresh IDへ変わります。これはSubstitutionのapplyがType treeへ再帰することで成立します。constraints fieldには適用されないため、本体Typeに限った保証です。

破れ方は、quantifier Vec漏れ、apply branch漏れ、および呼び出し側がscheme.tyを直接cloneすることです。capture pathのように意図的にscheme.tyを見る場所もあるため、すべてをinstantiateへ機械的に置換しません。

## B.5 lexical shadowing invariant

TypeEnv.lookupはcurrent scopeをparentより優先します。inner insertはouter cloneを変更しません。破れるとparameterがouter nameを参照したり、block localが漏れたりします。

ただしTypeVariableとsolverはenv scopeから独立して共有されます。inner Typeがouter Varと同じIDならsubstitution関係は残ります。名前scopeの独立を型状態全体のtransaction isolationと誤解しません。

## B.6 record-and-solve pairing invariant

driverのsemantic constraint生成地点では、観測用のrecordと実解決のunifyが対応することを意図しています。これが破れると、graphだけ正しい状態になったり、Typeだけ正しくgraphが欠けたりします。compile-timeに一体化されていないsoft invariantです。

reviewでは、stats increment、metrics breakdown、Constraint push、unify metric、unify_with_spanの五点を見ます。helper化する改善案はありますが、expected/actual/span/keyの柔軟性を保つ設計が必要です。

## B.7 finalization invariant

外部typed::TypedExprへ渡る各draft childはfinalizeを通り、Type labelへcurrent substitutionが反映されます。破れるとrootだけconcreteでchildにVarが残る、captureだけ古い、といった局所不整合になります。

TypedExprKindDraftへvariantを追加する際はmatch exhaustivenessが助けになりますが、variant内部に新しいType fieldを足す場合は、compileが通ってもapplyを忘れることがあります。そのため、field単位のtestが必要です。

## B.8 diagnostic locality invariant

unify failureは、call siteが渡したspanへTypecheckViolationとして結び付きます。Constraint自体にspanがないため、recordから後で完全復元するのではなく、即時のbridgeが必要です。これが破れると、正しいmismatchであっても、underline位置がcallee全体、annotation、argumentのいずれか不適切な箇所になります。

expected/actualの向きもUX invariantです。solver symmetryだけを理由に引数順を反転しません。

## B.9 observability non-interference invariant

metrics/telemetryを無効化または変更しても、coreのType解決のsemanticが変わらないことを意図しています。record methodはcounter加算のみ、telemetryはreport後のprojectionであるため、この不変条件は成立しやすいです。破れると、計測を有効にしたときだけ型が変わる重大なbugになります。

trace eprintlnも同様ですが、時間や順序のside effectはあります。将来parallel inferenceを導入すると、出力順が非決定的になり得ます。

# 付録C　手元で行う小さな実験

以下のlabは、新しいproduct featureを実装せず、既存挙動を観察するための小さなtest追加または一時的なdebugを想定しています。実験後に不要なprintを残しません。

## C.1 solverを単独で観察する

一つ目のtestでVar/Int、Arrow、App、Slice、Refを順にunifyし、毎回substitution.applyをassertします。二つ目でarity、constructor、mutabilityのmismatchを分けます。三つ目でdirect occursを確認します。各testは一つの理由だけで失敗させます。

chainを調べるtestではSubstitutionを直接作りa→b、b→Intを入れ、apply(a)==bをcurrent expectationとして確認します。この挙動をbug reportにする前に、doc noteとsourceが一致することを示します。

## C.2 schemeのfresh IDを観察する

TypeVariable aを使うArrow(a,a)とquantifiers[a]のSchemeを手で作ります。TypeVarGen defaultからinstantiateを二回呼び、最初がArrow(t0,t0)、二回目がArrow(t1,t1)で、両者が異なることをassertします。parameter/result内では同一であることも見ます。

constraintsへaを入れてもinstantiateのreturnがTypeだけであることを確認し、将来のAPI gapを記録します。testで存在しない挙動を期待せず、current contractを可視化します。

## C.3 env scopeを観察する

outerへx:Int、innerへx:Boolを入れ、lookup結果を比較します。また、innerへだけyを入れ、outer.lookup(y)==Noneとなることを確認します。surface Internalのbindingをinsert_with_surfaceできるmodule内unit testなら、lookup成功とlookup_source失敗を比較します。

free variable labでは、outer/simple a、inner/simple b、quantified cを置き、集合を出します。quantifier cもcurrent collectorへ入ることを明示し、generalization testの期待値を設計します。

## C.4 driverのstate transitionを観察する

公開integration testからはprivate substitutionを直接見られません。代わりにsourceを二型利用しfunction summary、typed module、constraints、metrics、violationsを観測します。必要ならcrate内unit testをdriver.rsに置きprivate helperへアクセスするが、巨大fileへtestを増やすtrade-offを考えます。

trace_enabledでstderrを出す方法はありますが、fresh Varごとの詳細traceを現実装が出すとは限りません。一時的なeprintlnを入れる場合は、env lookup、constraint push、substitution after unifyの三地点へ絞り、source span/nameも併記します。

## C.5 failure recoveryを比較する

同じfunction内で、一つのmismatchを前半に置いた場合と後半に置いた場合で、後続のsummary/typed treeがどう変わるかを見ます。二つのArrow parameterのうち第二だけを失敗させ、第一のsubstitutionが残るcurrent behaviorを、solver unitとdriver integrationで結び付けます。

violation code/span、件数、typed resultを一緒にsnapshotします。error countだけではrecovery品質を判断できません。

## C.6 telemetryを純粋projectionとして確認する

一つのTypecheckReportからtelemetryを二回作ります。generated_at以外のgraph/functions/metricsが同じか比較します。from_report前後でreportが変わらないこともcloneまたはserializeで確認できます。

export_dotへ存在しないpathを渡してもtelemetry construction自体がfile I/O errorを返さないことを確認します。path pointerとwriter責務の境界が実験で明確になります。

# 付録D　レビュー用チェックリスト

## D.1 representation review

- 新Typeがrecursive ownershipを有限sizeで表すか。
- kind、constructor、Display、Serialize名が一貫するか。
- contains、free variables、substitution applyが全Type childへ届くか。
- Unknownとfresh Varのどちらを使うかの理由が説明されているか。
- equality、coercion、alias expansionを混同していないか。

## D.2 inference branch review

- child expressionをすべて再帰推論したか。
- lexical scopeが必要な場所でenter_scopeしたか。
- fresh Typeを必要な単位で一度だけ作ったか。
- record、stats、metrics、unify、spanが対応しているか。
- dict ref IDsとtyped childを落としていないか。
- error後のfallback Typeと継続policyが既存branchに整合するか。

## D.3 polymorphism review

- bindingがgeneralize対象か、simpleか。
- envに捕まったVarを量化していないか。
- lookupごとにinstantiateしているか。
- mutable/expansive/annotationのcaseを分けたか。
- 一種類一回ではなく、異なる二種類で利用するtestがあるか。

## D.4 solver review

- 左右へcurrent substitutionを適用するか。
- arity、constructor、mutability等の非型field条件があるか。
- recursive childの順序とpartial mutationを理解しているか。
- occurs checkへ新variantが見えるか。
- failureをcallerがviolationへ変換するか。

## D.5 output review

- draftのrootと全childをfinalizeするか。
- report constraintとsolver solutionを同一視していないか。
- metrics名が実際の計測単位に合うか。
- telemetryのnode identityとresolution対象を明記したか。
- timestamp/path等の非決定・pointer fieldをtestで適切に扱うか。

## D.6 evidence review

- 説明した分岐を実sourceで再確認したか。
- code excerptが40行以下で、前後文が意味を説明するか。
- testのassertが何を保証し、何を保証しないか書いたか。
- 理論的な理想とcurrent implementationを明確に分けたか。
- 次巻対象のeffect/capability/trait詳細へ踏み込み過ぎていないか。

このchecklistは項目数で品質を水増しするものではありません。各項目は本文で追った具体的な破れ方――occurs漏れ、量化し過ぎ、recordだけ、finalize漏れ、telemetry誤読――へ対応します。review commentには該当source symbolと観測testを添えます。

# 付録E　境界ケースを深く読む

happy pathだけを説明すると、実装の個性は消えて一般的な型推論入門になります。この付録では、Reml current sourceのbranch差が表に出る境界ケースを追います。

## E.1 空の合成literal

空arrayはelementを一つも推論しません。それでもbranch冒頭でfresh element Typeを作り、最後にSliceへ包みます。constraintもunifyもないためVarは未解決です。空setも同様にSet<Var>になり得ます。空tupleは要素Vecが空のTuple Appであり、fresh elementを作りません。この三者は「empty literal」という一分類でも型情報の作り方が違います。

空recordはRecord<>相当のAppになる経路があり、named recordならdecl genericとalias expansionが関係します。空collectionへdefault typeを導入する時、array/setだけを変えるか、constructorごとのlanguage semanticsを設計します。

### ウォークスルー42――empty arrayをannotationで決める

<!-- walkthrough -->

`let xs: [Int] = []`を概念的に考えます。array draftはSlice(a)です。binding annotationはSlice(Int)です。unify_with_spanのSlice branchがelementのaとIntを比較し、a→Intになります。final_tyとdraft finalizationで[Int]になります。空array単独では決まらなくても、外側のannotationが同じTypeVariable identityへ情報を与えます。

もしannotation変換がSlice Appの`Slice<Int>`を作るなら、core solverにSlice App対Slice variantの特例がないため結果が変わります。これが、annotation representationとliteral representationの整合をtestする理由です。

## E.2 zero-argument ArrowとUnit

Type::arrowは空parametersを許し、Displayは`() -> T`になります。UnitはBuiltin Unitで、Displayは`()`ではなく`Unit`です。zero-argument functionとUnit valueは構造的に別です。call branchがcalleeをArrowへ合わせる時、argument数0ならzero-parameter Arrowが必要で、Unit Typeをcalleeにしても成功しません。

MIR normalizationでUnit labelを`() `に近い表現へ変える別helperがありますが、Type solverの段階で同一になるわけではありません。表示層の正規化をsemantic equalityへ逆輸入しません。

### ウォークスルー43――`f()`とUnit

<!-- walkthrough -->

fのscheme Typeが`() -> Int`なら、0引数callのexpected Arrow `() -> r`とunifyしてr→Intになります。f自体がUnitならArrow/Unit mismatchになります。source syntaxにparenthesesがあるという見た目だけでUnit引数一個の関数と誤解しません。空のparameter VecとVec[Unit]はarity 0対1です。

## E.3 constructor arityとpayload

TypeConstructorBindingはpayload None、tuple elements、record fieldsを持ちます。constructor_type_from_bindingはgeneric mapをfresh化し、payload typesを作り、parent TypeをAppにします。payloadがemptyならparent Typeそのもの、nonemptyならpayload typesからparentへのArrowです。

record payloadはfield typesをRecord App一つへまとめるので、source上複数fieldでもconstructor expected arityは1として扱うhelperがあります。tuple payloadはelements.lenになります。単純にfield数をfunction arityとしません。

constructor lookupはnormal value binding fallbackの後にあります。環境へ同名valueがあればそちらが優先され得ます。名前空間、surface、constructor tableの相互作用をintegration testで見ます。

### ウォークスルー44――`Some`

<!-- walkthrough -->

prelude lookupがなくてもidentifier fallbackはSomeへfresh tを作り、`(t)->Option<t>`を返します。`Some(1)`のcall unifyでt→Intとなり、resultはOption<Int>になります。別の`Some(true)`ではidentifier branchが再びfreshを作るため、Option<Bool>になります。

これはScheme table経由のpolymorphismとは異なる実装経路ですが、observable fresheningは同じです。将来Someを完全にprelude registryへ移すなら、fallbackとの二重定義、surface metadata、freshness testを確認します。

## E.4 Ref mutabilityとassignment mutability

Ref Typeのmutable flagとBinding.mutableは別の軸です。前者は参照型`&write T`か、後者は名前自体がvar bindingかを示します。ConstraintSolverはRef同士のmutable一致を見ます。assignment validationはenv Binding flagやtarget形を見ます。

`let r: &write Int = ...`はbinding自体がimmutableでも、rが指す先の参照Typeはmutableであり得ます。`var x: Int`はBindingがmutableですが、TypeはIntでRefではありません。この二つを一つのbooleanとして扱うと、代入と参照coercionの規則を壊します。

### ウォークスルー45――Ref mismatch

<!-- walkthrough -->

expected `&Int`、actual `&write Int`をunifyします。両Ref branchへ入りますが、mutableのfalse/trueが異なるため、target Int同士を比較する前にMismatchになります。current solverには、mutable referenceからimmutable referenceへのsubtypingはありません。

diagnosticでは元Ref構造がexpected/actualへ残ります。coercionを導入するならsolver equalityへ混ぜるか、unify前のcoercion phaseにするかを設計します。

## E.5 alias expansionとnewtype

TypeDeclKind Aliasはunify_with_span前にbodyへ展開されます。Newtypeは別のnominal Typeとして扱うべきで、alias resolverのbranchはkind==Aliasだけを見ます。MIR生成後にはnewtype label mapをunderlying representationへ適用する別処理があります。

source type equalityとbackend representation equalityは違います。UserId newtypeとIntをtype checkerで自動一致させず、MIR ABIで同じi64表現にすることは両立します。alias/newtypeを「どちらも別名」と一括りにしません。

### ウォークスルー46――Alias対Newtype

<!-- walkthrough -->

AliasId=Intならannotation AliasIdとliteral Intは展開後Builtin/Builtinで成功します。Newtype UserIdのTypeがApp UserIdならliteral IntとはApp/Builtin mismatchになり、constructorを介した明示構築が必要になります。後段MIRでUserId labelがInt/i64相当へmapされても、source型安全性を迂回しません。

## E.6 conditionのVarを許すこと

`check_bool_condition`はBoolだけでなくUnknownとVarをreturnで許します。これはVarをBoolへbindする操作ではありません。conditionを生む別constraintが後からIntへ決めても、このhelperを呼んだ時点でviolationが出ない可能性を考えます。通常、expression inferenceの他規則が型を決めますが、boolean requirementをsolver constraintとして強制する設計とは異なります。

このpolicyはrecoveryを優先し、未確定conditionへ早すぎるerrorを出しません。一方、最終的にnon-Boolへ解けた時の再検査passがなければ見逃し得ます。test `hindley_milner_flags_non_bool_condition`が具体literal等どのcaseを固定するか読みます。

### ウォークスルー47――未確定condition

<!-- walkthrough -->

condition Typeがaの時、check_bool_conditionは通すだけでSへa→Boolを入れません。then/else推論後もaに別constraintがなければVarのままです。明示的Bool制約へ変更するなら、Constraint record、unify metric、diagnostic span、Unknown recoveryを新たに設計する必要があります。

## E.7 matchのUnknown候補回復

match arm resultを単純に先頭型へfoldすると、回復用Unknownが先頭に来た時に全体もUnknownへ崩れやすくなります。current driverはbranch violationの有無を記録し、violationのないUnknownとconcreteの組合せではconcreteを優先します。さらに最後にも、candidate列からconcrete fallbackを探します。

このlogicは、Unknownが常に「型エラー」を意味するわけではないため複雑になります。namespace等の正常Unknown、unsupported fallback、body violationありのUnknownを区別するため、violation countの前後を補助signalにします。

### ウォークスルー48――Unknown先頭arm

<!-- walkthrough -->

第一armのbodyがrecovery上Unknownで新たなviolationがなく、第二armがIntなら、driverはexisting UnknownをIntへ置き換えます。第一armでviolationがあった場合は同じ優先条件にはならず、candidate fallbackもhad_violationsをskipします。結果Typeだけでなく、どのbranchに問題があったかがrecovery選択へ影響します。

## E.8 constraint graphは推論履歴ではない

Arrowに対する一回のEqual constraintから、solver内部ではparameter/resultへ複数回unifyします。しかしgraph builderはouter Constraint一件のleft/right labelからedgeを一本作ります。内部のb→Intやc→Boolは個別edgeとして復元しません。逆に、driverが細粒度のEqualを複数recordするbranchならedgeが増えます。

graphを「solver execution trace」として性能分析に使うと誤ります。関係の観測snapshotとして使い、実行回数はmetrics.unify_callsで確認します。さらに内部再帰を測るなら、solver instrumentationを追加します。

### ウォークスルー49――Arrow edge

<!-- walkthrough -->

Constraint Equal `(a)->b` と `(Int)->Bool` を一件recordします。graphは二つのArrow label nodeとEqual edgeを一本持ちます。solverはa/Intとb/Boolを再帰unifyして二つのentryを作ります。graph nodeにInt/Boolが別々に現れるとは限りません。表示の粒度が異なります。

## E.9 serializationとsemantic equality

Typeはserde tag `kind`、TypeKind/Builtin等はsnake_caseを使い、Scheme/Constraint/SubstitutionもSerializeします。serializationは観測・tooling contractですが、deserializeやroundtripがすべてderiveされているとは限りません。Constraint JSON roundtrip testがどの方向を使うか確認します。

IndexMapは出力順を安定させやすいですが、HashSetから作ったquantifier候補はdriverがID sortします。telemetry indexはconstraint走査順であり、generated timestampは非決定です。schema snapshotの安定性は、data structureの選択と明示的なsortの組合せで成立します。

TypeのDisplay labelを変更する時、diagnostic、typed module/MIR label、telemetry node key、test expectationが変わります。serde structural TypeとString labelのconsumerを別々に検索します。

## E.10 complexityと所有権

Type traversalは木のsizeに比例します。unifyは対応するType treeを再帰し、各再帰の冒頭でsubstitution.applyがさらに木をたどるため、深い型と長いchainでは単純な線形以上のcostになり得ます。applyがentry lookupにIndexMapを使うcostや、cloneによるallocationもあります。

TypeEnv::enter_scopeはself.cloneをBoxへ入れます。深いnested blocks/lambdasと大きなprelude envではclone costが積み上がります。current designには、borrow complexityを抑え、実装を明瞭にする利点があります。performance改善でRc/arena/persistent mapへ変えるなら、mutation isolation、lookup lifetime、Send/Sync、serializationを再設計します。

metricsは時間やallocationを測らないので、counterだけからbottleneckを断定できません。bench/profileを別途行い、正しさtestと性能testを分けます。

## E.11 thread safetyとglobal state

TypeVarGenとConstraintSolverは普通のmutable structで、InferStateが`&mut`を持ちます。current recursive inferenceはRustのborrow checkerにより同時mutable accessを防ぎます。関数を並列化するには、solver/generatorの共有を分割または同期する必要があります。

GLOBAL_TYPECHECK_CONFIGのOnceCellはglobal one-time initializationを提供しますが、testごとに別configへresetできません。明示的なconfig引数を持つTypecheckDriverとの二経路があります。library embeddingでは、global accessorの初回呼び出し順をdocumentします。

## E.12 本巻のsource coverageを自分で監査する

最後に、読者自身がcoverageを確認する方法を示します。9つのtarget fileごとに少なくとも一つの固有anchorが本文にあり、source mapでsymbol範囲と主要質問に対応します。anchorは検索可能な読書の入口であり、同じanchorを複数節へ置きません。

code excerptは原文を大量転載するためでなく、分岐の要所を正確に見るために置きます。一抜粋40行以下を守り、周囲の本文で所有権、前後state、非保証を説明します。引用しなかったdriver branchもsource tourと変更recipeから到達できるようにします。

テストcoverageは件数ではなく契約で測ります。solverの三つのtest、HM integration、array empty/nested、report serialization、core error projectionを組み合わせ、representation、solution、driver、outputを縦断します。すべてpassしても、V07対象のeffect/capabilityの全面保証とはしません。

この監査方法まで含めて、本巻は「型システムの要点まとめ」ではなく、実装を読み、問い、変更し、検証するための一冊になります。

## E.13 最後の読解課題――一件の不具合報告を閉じる

実務では「多相型がおかしい」のようにcomponent名付きで報告されるとは限りません。「editorでは戻り値がUnknownだが、constraint JSONにはIntがある」「同じ関数を一回呼ぶと通り、二回目をBoolで呼ぶと落ちる」といった症状から始まります。最後の課題として、次の順で証拠を集めます。

まず最小sourceを作り、parser ASTが意図したLambda、Call、annotationを持つことを確認します。次にreportのviolations、function summary、typed module、constraints、metricsを同じrunから保存します。異なるrunのTypeVariable番号やtimestampを混ぜません。constraintに関係があるのにunify_callsが増えていなければrecord/solve pairing、二利用だけ落ちるならscheme/generalization、typed childだけ古ければfinalizationを第一候補にします。

候補を決めたら小さい層へ降ります。Schemeならquantifiersと二回instantiate、solverならunify前後のsubstitution、envならlookupとlookup_sourceを分けて観察します。巨大driverへprintを大量に入れる前に、unit levelで仮説を反証します。仮説が残った時だけdriverの該当縦断へinstrumentationを置きます。

修正後は、最小再現test、隣接する正常case、反対側の失敗caseを揃えます。たとえば汎化修正ならInt/Bool二利用が成功し、outer envに捕まったVarは過剰量化されず、expansive valueはmonomorphicのままであることを見ます。solver rollbackなら成功unifyのentry、後半failure時のstate、driver diagnosticを分けます。

最後に観測面を閉じます。typed Typeだけでなくconstraint graph、metrics breakdown、violation span/message、serializationが意図どおりか確認します。実装変更が正しくても本巻の説明とcurrent truthがずれたなら、source map、本文の非保証、test説明を更新します。仕様、実装、解説、証拠の四つが同じ契約を指した時に、不具合報告は閉じられます。

この手順は型推論を特別な数学black boxから、追跡できるsoftware systemへ戻します。Typeの木、Schemeのbinder、Envのscope、Constraintのrecord、Substitutionのstate、final typed outputのどこで情報が変わったかを一段ずつ確かめれば、20,000行のdriverでも調査は有限になります。

### Static Traits v1追補: Schemeとcanonical proof

constraint付きSchemeは型quantifierとstructured obligationを同じsubstitutionでinstantiateします。canonical goalはtrait definition package/module/declaration、Self、全明示引数を含み、generic impl headを構造unificationします。nested requirement、supertrait、associated type projectionは同じmodule fuelを消費し、missing、ambiguity、cycle、growth、free variable、resource limitを成功候補へ回復しません。選択後のproofがTyped/MIR dictionaryの唯一のauthorityです。
