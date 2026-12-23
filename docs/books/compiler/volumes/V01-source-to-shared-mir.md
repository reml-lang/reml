---
title: "Reml コンパイラ・ソースコード完全解説 分冊1"
subtitle: "Remlソースから共有MIRまで"
volume: "V01"
baseline_edition: "SCC2-ED20-RPDEH"
revision_plan: "RCBR"
lang: "ja-JP"
---

# Remlソースから共有MIRまで

> **2026-09-21 current差分:** 旧 `conductor` AST/Typed/MIRに関する後続の記述は廃止前baselineの読解記録である。現行経路は通常callから `ExecutionGraph` を抽出し、`MirModule.execution_graphs` と共有validatorへ渡す。旧専用fieldは現行製品から撤去する。

## 1. この分冊でたどる一本の道

コンパイラのソースコードを初めて開くと、ファイルの多さに圧倒されるかもしれません。しかし、本当に困るのはファイル数そのものではありません。目の前の型や関数が、変換全体のどこに位置し、何を受け取り、次に何を渡すのか分からないことです。

たとえば字句解析器の`Token`だけを読むと、多数の列挙型を暗記する作業に見えます。構文解析器との境界を知らなければ、どの項目が後段で必要になるのか判断できません。型検査器の大きな処理を途中から読む場合も同じです。入力となる構文木と、出力となる型付き構文木を先に見分けなければ、個々の分岐を追っても全体像は組み上がりません。

そこで最初の分冊では、一つの短いRemlプログラムを道案内にします。このプログラムを入口から共有MIRまで追い、途中で表現が変わるたびに、次の三つを確かめます。

1. その段階は、直前の段階から何を受け取るのでしょうか。
2. どの情報を新しく加え、どの構造を組み替えるのでしょうか。
3. 後段へ何を渡し、何を内部へ閉じ込めるのでしょうか。

この三問を持っていれば、大きな関数を開いたときも、細部へ入る前に役割を見定められます。

### 道案内に使うプログラム

対象は`spec/source/cases/core/literals/bnf-literal-string-raw-multiline.reml`です。この例には、モジュール宣言、`use`、モジュール直下の二つの束縛、raw文字列、複数行文字列、戻り型を持つ`main`、文字列の二項演算が含まれます。

単なる`fn main() = 1`より少しだけ複雑ですが、その分、ソースコード上の位置、文字列の種類を表す付加情報、モジュール初期化、式ごとの型、MIR内の参照関係を一度に観察できます。一方で、`effect`、`trait`、FFI、複雑な制御構造は含みません。最初の縦断で扱う情報を増やしすぎず、変換の要所を見られる例です。

このファイルが通る中心経路を、まず一本の図として見ておきます。

```mermaid
flowchart LR
    A["Remlソースコード"] --> B["LexOutput: Token + 診断"]
    B --> C["parser::ast::Module"]
    C --> D["typeck::TypecheckReport"]
    D --> E["semantics::typed::TypedModule"]
    E --> F["semantics::mir::MirModule"]
    F --> G["frontend-mir/0.2 JSON"]
    G --> H["interpreter / LLVM backend"]
```

ここにある矢印は、「関数を一回呼ぶ」という意味だけではありません。境界を越えるたびに、プログラムに対する問いが変わります。

| 段階 | 主に答える問い | 増える、または組み替わる情報 |
| --- | --- | --- |
| ソースコード | 利用者は何を書いたか | 文字列そのもの、行と位置 |
| `Token`列 | どの範囲が名前、文字列、記号か | 字句の種別、byte範囲、literal metadata |
| AST | 宣言と式はどう入れ子になるか | `Module`、`Function`、`Expr`の木構造 |
| 型付きAST | 各式はどの型と解決結果を持つか | 型、辞書参照、正準API IDなど |
| MIR | 後段はどの単位と参照で処理するか | 関数単位の配列、式ID、初期化関数 |
| MIR JSON | 別crateへ何を契約として渡すか | schema、producer、target contract |

字句解析器はソースコードを字句へ分け、各`Token`にbyte単位の範囲を付けます。構文解析器はkeywordや記号の列から`Module`、`Function`、`Expr`という木を作ります。型検査は、その木の式ごとに型や解決済みの意味情報を加え、`TypedModule`を作ります。MIR loweringは、木として所有されていた式を、数値IDで参照し合う関数単位の配列へ組み替えます。最後にschema、producer、target contractを添え、別crateが検証して読めるJSONにします。

### 「受け渡し形式」として共有MIRを見る

共有MIRは、単にJSONへ直した構文木ではありません。`frontend`内部の値から、`interpreter`やLLVM `backend`が必要とする意味だけを選び、別の所有者へ渡せる形にしたものです。このような表現を、本書では「受け渡し形式」と呼びます。必要な場合には原語の`transport`も併記します。

Rustの参照を含む内部ASTは、一つの処理と生存期間の中では便利です。しかし、そのままファイルへ保存したり、別crateが独立して読み込んだりはできません。共有MIRでは、後段が必要とする情報を所有値として運びます。同時に、`frontend`の作業状態や内部だけで使う補助情報は外へ出しません。

したがって受け渡し形式を設計するとは、直列化の方法だけを決めることではありません。「何を互換性のある契約として残すか」と「何を実装詳細として閉じ込めるか」を決めることです。この視点は、後でMIR schemaを変更するときに重要になります。

### この分冊で理解する範囲

この分冊を読み終えた時点で、字句解析や型推論の全アルゴリズムを理解する必要はありません。まず得たいのは、実際のパスとシンボルを使い、入口から共有MIRまで自力で戻ってこられる地図です。

具体的には、次の順で開きます。

1. `compiler/frontend/src/bin/reml_frontend.rs`の`run_frontend`
2. `ParserDriver::parse_with_options_and_run_config`
3. `TypecheckDriver::infer_module`
4. `MirModule::from_typed_module`
5. `--emit-mir`が成果物を公開する条件

長い関数名を覚える必要はありません。前の処理から受け取る値と、次へ返す値を確認しながら、この順序で進みます。

この一本の道を確立しておけば、後続分冊で字句解析、構文解析、型検査、`backend`を個別に深く読んでも、自分が変換のどこにいるかを見失いにくくなります。次節では、ここで選んだ短いプログラムを実際に変換し、同じ意味が各段階でどのような姿になるかを比べます。

## 2. 最小例を実際に変換する

前節では、ソースコードから共有MIRまでの地図を見ました。ここでは、その地図の上を実際に歩きます。目的はコマンドを成功させることだけではありません。同じプログラムが各段階でどのように見え、どの情報が加わり、どの情報が保たれるかを比較します。

### まず四つの観察点を決める

今回の入力は次のRemlプログラムです。行番号ではなく、変換後にも探したい情報へ注目してください。

```reml
module Spec.Language.Chapter1.Literals.StringRawMultiline

use std.errors

let raw_path = r"C:\\phase4\\migration"
let multiline = """
Phase4 bootstrap plan
includes parser + runtime
"""

fn main() -> string {
  raw_path + " | " + multiline
}
```

観察点は四つあります。

1. `raw_path`は`raw`形式の文字列です。通常文字列のエスケープ処理を適用しないという種類の情報が、後段まで残るかを見ます。
2. `multiline`は改行を含む複数行文字列です。`raw`形式と同じ`StringLiteral`になっても、種類を区別できるかを見ます。
3. `main`の本体には二つの`+`があります。構文木の入れ子と、MIRの式ID参照を比較します。
4. `raw_path`と`multiline`はモジュール直下の束縛です。共有MIRで初期化処理へ変換される様子を見ます。

このように観察点を先に決めると、大きなJSONを上から順に読む必要がありません。各成果物の中で同じ四項目を探せば、変換前後の対応を追えます。

### 三つの中間成果物を出力する

再現コマンドでは、CLIの通常JSON出力に加えて、字句列、型付きAST、MIRをそれぞれファイルへ出力します。

```console
reml_frontend \
  --output json \
  --emit-tokens tokens.json \
  --emit-typed-ast typed.json \
  --emit-mir mir.json \
  spec/source/cases/core/literals/bnf-literal-string-raw-multiline.reml
```

SCC2の固定コミットで取得した実行記録では、終了コードは0でした。字句ファイルは4,064 byte、型付きASTは4,672 byte、MIRは17,963 byteです。これらのbyte数は性能目標ではなく、当時の成果物を識別する観測値です。実装や直列化方式が変われば、意味を保ったまま大きさが変わることがあります。

ここでいう**成果物**は、英語でartifactと呼ばれるものです。処理の結果として保存されるか、後段へ受け渡される値を指します。コンパイラ内部の値がすべて成果物になるわけではありません。たとえば`ConstraintSolver`の計算途中の状態は型検査に必要ですが、通常のMIR利用者へは渡しません。一方、`mir.json`は`frontend`と`backend`の境界を越えるため、schemaと互換性を含む成果物です。

三つの成果物では、同じ観察点が次のように見えます。

| 成果物 | raw・複数行文字列 | `main`の式 | モジュール直下の束縛 |
| --- | --- | --- | --- |
| 字句列 | `StringLiteral`と`StringKind`、byte span | 二つの`+` | `KeywordLet`と識別子 |
| 型付きAST | 文字列値、種類、`ty: "Str"` | 入れ子の`binary`と各式の型 | 型付きのmodule binding |
| MIR | `MirStringKind`を持つliteral | `left`、`right`による式ID参照 | 隠し関数と`__reml_module_init` |

表は結論の要約です。次に、それぞれを順に観察します。

### 字句列でソースコード上の違いを見る

字句列の先頭は`KeywordModule`、`UpperIdentifier("Spec")`、`Dot`、`UpperIdentifier("Language")`と続きます。構文解析器へ渡す前に、`module`という予約語と、モジュールパスを構成する名前・記号が分けられています。

`raw`形式の文字列は`StringLiteral`で、`LiteralMetadata::String { kind: Raw }`を持ちます。複数行文字列も字句種別は`StringLiteral`ですが、種類は`Multiline`です。つまり「どちらも文字列リテラルである」という共通点と、「ソースコード上の書き方が違う」という差の両方が表現されています。

`Token`が持つspanはbyte単位の半開区間です。この位置があるため、後段で診断を作るとき、元のソースコードのどこを指すかを復元できます。ただし、byte位置は画面上の文字数やLSPのUTF-16位置と同じではありません。座標変換の詳細は後の節で扱います。

### 型付きASTで式ごとの確定情報を見る

型付きASTでは、`main`の本体は`block`であり、その末尾式は外側の`binary`です。外側の左辺に、もう一つの`binary`が入ります。これは`raw_path + " | " + multiline`が左結合で構文解析された形です。

各identifier、literal、binary、blockには`ty: "Str"`が付きます。ここから、型検査は関数の戻り型だけを決める処理ではないと分かります。後段が式ごとの意味を判断できるように、構文木の各節点へ型情報を付けています。

モジュール直下の`raw_path`と`multiline`も、単なる名前と式の組ではなく、型を持つモジュール束縛として表現されます。どの情報が型検査で増えたかを見たいときは、ASTと型付きASTの同じ式を比べると効果的です。

### MIRで木からID参照への変化を見る

MIRでも二項演算の意味は残りますが、子式を`Box`で直接所有する木ではありません。`left: 0`、`right: 1`のように、式配列内の数値IDで参照します。この表現なら、後段は式を安定した番号で参照し、検証・直列化・loweringを行えます。

モジュール直下の束縛は、初期化可能な隠し関数と、モジュール束縛のmetadataへ変換されます。さらに`__reml_module_init`が作られ、モジュール初期化の順序をMIR上で扱えるようになります。ソースコードにはこの関数名が書かれていません。MIR loweringが、後段の実行に必要な構造を補った結果です。

ここで重要なのは、「形が変わること」と「意味を失うこと」を区別することです。木が式ID配列へ変わっても、二項演算の左右関係は残ります。モジュール束縛が隠し関数へ変わっても、初期化する値と順序は残らなければなりません。

### 成功記録が保証する範囲

この入力について、SCC2-X0001は`frontend`が診断なしで型付きASTと共有MIRを出力し、MIR headerが`frontend-mir/0.2`であることを確認しています。続くSCC2-X0002は、そのMIRをLLVM `backend`が読み、header互換性の検査を通ってLLVM IRを生成できることを確認しています。

しかし、MIRを出力できたことだけでnative実行形式の生成・link・実行まで成功したとはいえません。LLVM IRの生成とruntime linkは別の契約です。また、この一例が成功しても、`Token`の全variantや全型推論規則を検証したことにはなりません。

この区別は、証拠を読むときの基本です。成功した経路、観測した出口、到達していない後段を分けて記録します。最初の縦断は経路を確立する証拠であり、各責務の完全なテストスイートを置き換えるものではありません。

### 同じプログラムを何度も表現する理由

ソースコード、字句列、AST、型付きAST、MIRが同じプログラムを表すなら、一つの万能なデータ構造で済ませたくなるかもしれません。しかし、それぞれが答える問いは異なります。

- ソースコードは「利用者が何を書いたか」を最も忠実に保持します。
- 字句列は「どの範囲がkeyword、識別子、literal、記号か」に答えます。
- ASTは「宣言と式がどのように包含されるか」に答えます。
- 型付きASTは「各式がどの型と解決済み操作を持つか」に答えます。
- MIRは「後段がどの順序と参照で処理できるか」に答えます。

万能な構造を使うと、まだ型が分からない構文解析の段階でも、型の項目へ仮値を入れなければなりません。すると「まだ計算していない」と「計算した結果が`unknown`だった」を区別しにくくなります。反対に、`backend`には不要なコメントや構文解析の回復状態まで運べば、公開schemaが`frontend`内部の変更へ強く結び付きます。

段階ごとに型を分ける設計は、計算がどこまで進んだかをRustの型で表します。それぞれの構成要素が所有する責務を狭め、後段へ渡せる値を明確にします。

### 情報を保てているか監査する

表現を分けると、変換のたびに必要な情報を落とす危険も生まれます。ソースコード上の綴りとliteral valueの差、byte span、関数の可視性、`async`や`unsafe`のflag、正準API ID、辞書参照などは、必要とする利用者まで届かなければなりません。

今回の`raw`形式の文字列は小さな監査例になります。字句では元の綴りと`StringKind::Raw`を持ちます。ASTと型付きASTでは区切り記号を除いた値と`raw`の種類を持ちます。MIRのリテラルでも値と`MirStringKind::Raw`が残ります。

もし型付きASTまでは`raw`の種類があるのに、MIRで通常文字列へ潰れていたらどうなるでしょうか。`interpreter`や`backend`が、値をすでにエスケープ処理したものとして扱うのか、まだ処理が必要なものとして扱うのか判断を誤る可能性があります。変換の前後で同じ事実を追うと、局所的なテストだけでは見つけにくい情報の断線を検出できます。

新しいAST項目を追加するときも同じです。型付きASTとMIRのどこへ引き継ぐか、意図的に捨てるならなぜ後段に不要なのかを説明できる必要があります。この問いを持つことが、単なるデバッグを情報保存の監査へ変えます。

ここまでで、同じ入力を複数の表現で比較する準備ができました。次節ではCLIの入口を開き、これらの処理がどの順序で呼ばれ、どの条件でMIRを外部へ公開するのかを追います。

<a id="cli-entry"></a>

## 3. CLIは変換だけでなく、公開判断まで統括する

<!-- walkthrough -->

前節では、一つの入力が字句列、型付きAST、MIRへ姿を変える様子を観察しました。ここでは、その変換を誰が、どの条件で進めるのかを読みます。入口は`compiler/frontend/src/bin/reml_frontend.rs`です。この節で追う問いは三つあります。

1. CLIはどの処理経路を選びますか。
2. ソースコードの誤りと、処理系を動かせない失敗をどう区別しますか。
3. 内部で作られたMIRを、いつ外部成果物として公開しますか。

この三問を持って読むと、長い`run_cli`と`run_frontend`を上から一行ずつ暗記せずに済みます。

### `main`から通常コンパイル経路まで

バイナリの`main`は、macOSとLinuxでは`run_cli()`を直接呼びます。Windowsでは8 MiBのスタックを持つ作業スレッドを作ってから`run_cli()`を呼びます。これは構文解析や型検査の意味を変える分岐ではなく、CLIプロセスへ与える実行資源の差です。V01の固定traceはmacOS/aarch64で採取しているため、`#[cfg(not(windows))]`側を通ります。

`run_cli`へ入っても、すぐ通常コンパイルが始まるとは限りません。整形、プラグイン、capabilityの各コマンドは早期returnします。続いて引数を解析し、LSPモードなら標準入出力サーバーへ移ります。これらに該当しない場合に、監査用の`PipelineDescriptor`を作り、`run_frontend(&args)`を呼びます。

責務だけを残すと、入口は次のように読めます。これは説明用の縮約であり、実装をそのまま転記したものではありません。

```rust
run_special_commands_if_requested()?;
let args = parse_args()?;
if args.lsp_mode {
    return run_lsp_stdio_mode(&args);
}

match run_frontend(&args) {
    Ok(result) => {
        emit_cli_output(args.output_format, &result.envelope, ...)?;
        std::process::exit(result.exit_code.value());
    }
    Err(error) => Err(error),
}
```

したがって、CLIは構文解析関数の薄いラッパーではありません。コマンド選択、設定、監査イベント、出力形式、終了コードというプロセス境界の契約を一か所で統括しています。

### 二種類の「失敗」を分ける

`run_frontend`の戻り値は`Result<CliRunResult, Box<dyn Error>>`です。しかし、利用者のRemlプログラムに誤りがあるたびに`Err`になるわけではありません。ここは最初に区別しておくと、後の診断処理を読み違えません。

| 種類 | 代表例 | 表し方 | 外部からの観測 |
| --- | --- | --- | --- |
| パイプラインを成立させられない失敗 | 入力ファイルを読めない、設定を導入できない、成果物を書けない | Rustの`Err` | `pipeline_failed`、呼出し側のエラー |
| 利用者プログラムの診断 | 構文誤り、型誤り、manifestとの不一致 | `Ok(CliRunResult)`内の診断と終了コード | JSONまたはhuman出力、通常は終了コード1 |

後者を`Ok`に収めるのは、成功扱いにするためではありません。診断一覧、実行要約、終了コードを一つの`CliDiagnosticEnvelope`として整形し、機械可読な形でも返すためです。Rustの`Result`は「CLI内部の処理を最後まで組み立てられたか」を表し、`CliExitCode`は「入力プログラムを受理できたか」を表します。二つは同じ軸ではありません。

### ソースの所有者と観測用の追加pass

`run_frontend`は入力を`fs::read_to_string`で読み、`Arc<str>`へ変換します。`Arc`は参照カウント付きの共有所有ポインタです。通常経路では`shared_source.as_ref()`から`&str`を得て構文解析器へ渡すため、ソース本文の所有者はCLI側に残り、字句解析器と構文解析器は呼出し中だけ借用します。parse-driver経路では`Arc::clone`を渡しても、文字列本体をその場で複製するわけではありません。

`--emit-tokens`を指定すると、CLIは`lex_source_with_options`を明示的に呼んで字句列JSONを書きます。その後、通常の構文解析器も内部で字句解析を行います。したがって、現在の`--emit-tokens`は後段へ字句列を再利用させるキャッシュではなく、観測用の追加passです。「成果物を一つ増やしただけだから計算も共有される」とは限りません。ここでは実行時間や割当量を測定していないため、性能差までは断定しません。

### 構文解析からMIR候補まで

CLIは`RunConfig`から`ParserOptions`を作ります。streamingが有効なら`StreamingRunner`を、無効なら`ParserDriver::parse_with_options_and_run_config`を選びます。V01の最小例は通常の非streaming経路です。

構文解析後の分岐は、次の順に読むと追いやすくなります。

1. `--emit-diagnostics`によるparse-onlyなら型検査を行いません。
2. parse結果の`value`が`Some(Module)`なら、`TypecheckDriver::infer_module`を呼びます。
3. ASTが得られなければ空の`TypecheckReport`を使い、壊れた参照を型検査へ渡しません。
4. parser、typecheck、manifest、runtime、test由来の診断を集約します。
5. 集約した診断と`TypecheckReport`から、MIRを公開できるか判断します。

全体の関係は次のとおりです。

```mermaid
flowchart TD
    A["run_cli"] --> B["run_frontend"]
    B --> C{"source read / config OK?"}
    C -- no --> D["Rust Err: pipeline failure"]
    C -- yes --> E["parse"]
    E --> F{"AST exists?"}
    F -- no --> G["parser diagnostics"]
    F -- yes --> H["typecheck + MIR candidate"]
    H --> I["merge diagnostics"]
    G --> I
    I --> J{"publish条件を満たす?"}
    J -- yes --> K["requested MIR artifactを出力"]
    J -- no --> L["MIR artifactを公開しない"]
    K --> M["envelope + exit code"]
    L --> M
```

### 値の存在と成果物の公開を分ける

図の`MIR candidate`という表現が重要です。型検査側でMIRが作られていても、CLIが`--emit-mir`の出力先へ必ず書くわけではありません。現行実装の`can_publish_mir`は、おおむね次の条件をまとめています。

- parse-onlyではありません。
- `typeck_report.can_publish_mir()`が真です。
- 集約済み診断にerrorがありません。
- `--fail-on-warning`時にwarningが残っていません。

この判定は診断表示用filterやaudit policyを適用する前に行われます。したがって、表示からerrorを隠しただけでMIRを公開できるようにはなりません。また、診断が一件でもあれば常に非公開になるわけでもなく、失敗扱いでないwarningは許容され得ます。旧稿の「診断列が空なら公開する」という読み方より、現在のsourceに即した条件です。

さらに、`--emit-mir`が指定されていなければ、公開可能でもファイルは作りません。一方で、型付きASTやconstraintsなどはそれぞれ別の出力条件を持ちます。ある成果物のGateを、別の成果物へそのまま一般化しないことが大切です。

ここまでで、CLIを「処理を順番に呼ぶ場所」だけでなく「外部へ何を見せてよいかを決める場所」として読めました。次節では、どの中間表現にも受け渡される`Span`を追い、値が変わっても元ソースとの対応を保つ仕組みを確認します。

<a id="span-contract"></a>

## 4. `Span`は変換を横切る座標系である

ソースを字句列へ変えると、空白やコメントの多くは後段の構造から消えます。ASTでは括弧やコンマの一部が木の形へ吸収されます。型付きASTでは型情報が増え、MIRでは木の参照関係がIDへ変わります。それでも診断やデバッグ情報は、「元のソースのどこに対応するか」を示さなければなりません。

この節では、`compiler/syntax/src/span.rs`の`Span`を読みます。問いは、「表現が変わっても、同じソース位置をどう指し続けるか」です。

### 二つの数値で表す半開区間

`Span`は`start`と`end`という二つの`u32`を持ち、UTF-8ソース上のバイト範囲`[start, end)`を表します。これは先頭を含み、末尾を含まない半開区間です。

たとえば`[7, 11)`は、バイト位置7、8、9、10を含みます。長さは`11 - 7 = 4`です。次の範囲を`[11, 15)`とすれば、重ならず、隙間もなく接続できます。Rustのrangeやsliceと同じ形なので、切り出しや長さの計算と合わせやすい表現です。

```text
位置:  7   8   9  10 | 11  12  13  14
範囲: [-----------)  [-----------)
       [7, 11)        [11, 15)
```

`Span::new(start, end)`は、`end < start`ならpanicせず、`end`を`start`へ丸めて空範囲にします。`len`も`saturating_sub`を使い、逆転した値によるunderflowを避けます。これは位置計算の誤りを正しい場所へ修復する処理ではありません。「少なくとも逆向きの範囲を後段へ流さない」という防御です。生成側の誤りを検出するtestは、これとは別に必要です。

### 一つの例を三段階で追う

V01の固定traceでは、字句列の`module`が`[0, 6)`、`Spec`が`[7, 11)`、raw文字列が`[151, 175)`、複数行文字列が`[192, 247)`です。型付きASTでは`main`関数全体が`[249, 300)`、本体blockが`[266, 300)`、末尾式が`[270, 298)`になります。

重要なのは数値を暗記することではなく、次の対応を確認できることです。

| 表現 | `Span`が指す対象 | 読者が確認できること |
| --- | --- | --- |
| 字句列 | キーワード、識別子、リテラルなどの入力片 | 字句分類がどの入力から生じたか |
| AST・型付きAST | 式、宣言、blockなどの構文範囲 | 診断対象となる構造がどこに書かれたか |
| MIR debug情報 | 式IDなどと結び付いたソース範囲 | 平坦化されたIDを元の式へ戻せるか |

木がID配列へ変わっても同じバイト座標を保つため、MIRの式IDから元ソースの行へ戻れます。`Span`は各段階の意味値を同じ型にするものではなく、異なる意味値へ共通の参照軸を与えるものです。

### バイト位置を画面上の列と混同しない

`Span`の数値は、画面上の「文字数」や「列番号」ではありません。ASCIIだけの入力では一致して見えますが、日本語や絵文字はUTF-8で複数バイトを使います。また、LSPクライアントとの位置交換にはUTF-16コード単位を使う場合があり、端末表示では書記素クラスタや表示幅も関係します。

```text
Span                    UTF-8のバイト範囲
表示用の行・列           改行と表示規則を使って変換
LSPのPosition           negotiated encodingに合わせて変換
```

したがって、`span.start`をそのまま画面のcolumnとして出すと、非ASCII文字より後ろで位置がずれます。`Span`は万能座標ではありません。frontend内部の基準座標を一つに固定し、JSON診断やLSPなどの境界で別の座標へ変換する設計です。

### 値を変えても位置を残す

`SpanTagged<T>`は、値`T`と`Span`を組にする汎用wrapperです。`map`は値だけを別の型へ変換し、同じspanを新しい`SpanTagged<U>`へ引き継ぎます。

```rust
let tagged = SpanTagged::new("42", Span::new(10, 12));
let parsed = tagged.map(|text| text.parse::<u32>().unwrap());

assert_eq!(parsed.value, 42);
assert_eq!(parsed.span, Span::new(10, 12));
```

この例では、文字列`"42"`が整数`42`へ変わっても、由来は`[10, 12)`のままです。すべてのAST nodeが`SpanTagged`を使うわけではなく、型自身が`span` fieldを持つ場合もあります。しかし設計上の問いは同じです。「値を変換したとき、由来を意図せず捨てていないか」を確認します。

### `Span`が壊れたときに失うもの

位置情報は、デバッグ時だけ使う飾りではありません。

- 構文解析のrecoveryは、最遠のerror位置と期待した字句を結び付けます。
- 型検査の診断は、不一致が生じた式を指します。
- fix-itは、置換・削除する入力範囲を指定します。
- MIR debug情報は、式IDとソース範囲を対応付けます。

新しいAST nodeを追加した際にspanを入れ忘れても、値の変換だけなら通る場合があります。しかし、診断が空範囲を指したり、デバッグ情報から元の式へ戻れなくなったりします。そのため変更時には、「nodeが作られたか」だけでなく「入力範囲がどこからどこへ渡ったか」もtestで確認します。

ここまでで、`Span`が異なる中間表現を横断する座標契約だと分かりました。次節では、`Span`と分類、入力表記、リテラル情報をまとめて構文解析器へ渡す`Token`を読みます。

<a id="token-contract"></a>

## 5. tokenは文字列断片ではなく、parserとの契約である

前節の`Span`だけでは、「その場所に何が書かれていたか」は分かりません。構文解析器には、位置に加えて、字句の分類と後段で必要になる情報を渡す必要があります。その受け渡し単位が`compiler/syntax/src/token.rs`の`Token`です。

この節では、`Token`を単なる切り出し文字列としてではなく、字句解析器が済ませた判断を構文解析器へ渡す契約として読みます。

### 四つのfieldを役割で分ける

`Token`は四つのfieldを持ちます。

| field | 役割 | 例 |
| --- | --- | --- |
| `kind` | 構文上の分類 | `KeywordLet`、`Identifier`、`StringLiteral` |
| `span` | 元ソースのバイト範囲 | `[7, 11)` |
| `lexeme` | 必要な場合に保持する入力表記 | `Some("name")`、`Some("0xff")` |
| `literal` | リテラル固有の補助情報 | `IntBase::Hexadecimal`、`StringKind::Raw` |

すべてのtokenが`lexeme`を持つわけではありません。`.`や`(`のような記号は、`TokenKind::Dot`や`TokenKind::LParen`だけで構文上の意味が決まるため、同じ綴りを各tokenへ複製する必要がありません。一方、識別子やリテラルでは、名前や値を作るために入力片が必要なので、所有する`String`として保持します。

`Token::new`、`Token::with_lexeme`、`Token::with_literal`という三つのconstructorを見ると、情報量を段階的に増やす意図が分かります。どのtokenにも空の補助fieldを機械的に埋めるのではなく、consumerが必要とする情報だけを持たせます。

### 所有する理由と、その代償

必要な`lexeme`を`String`として所有するため、`Token`は元ソースの`&str` sliceの寿命に直接縛られません。これにより、`LexOutput`をserializeしてCLIの字句列成果物にしたり、字句列を独立した`Vec<Token>`として構文解析器へ渡したりできます。

一方で、識別子やリテラルごとに文字列のallocationが生じる可能性があります。この章では割当回数や実行時間を測っていないため、性能面で最適だとは断定しません。sourceから言えるのは、現在の境界が「借用を最小化すること」よりも、「所有権を明確にし、観測・直列化できること」を選んでいるという点です。

### 分類は後段の分岐を減らす

`TokenKind`には多くのvariantがありますが、最初から一覧を暗記する必要はありません。読むべきなのは、字句解析器がどこまで判断を済ませ、構文解析器のどの分岐を減らしているかです。

- `fn`は一般識別子ではなく`KeywordFn`になります。
- 小文字で始まる名前は`Identifier`、大文字で始まる名前は`UpperIdentifier`になります。
- `r"..."`と`"""..."""`は、ともに`StringLiteral`です。
- 文字列形式の差は`LiteralMetadata::String { kind }`に残ります。

たとえば構文解析器は、関数宣言の入口で文字列`"fn"`を毎回比較せず、`KeywordFn`を期待できます。また、raw文字列専用のtoken kindを増やさずに、リテラルを受理した後で`StringKind::Raw`を値へ引き継げます。「分類」と「同じ分類内の補助情報」を分けているわけです。

### lexemeとvalueを区別する

**lexeme**はソースに書かれた入力表記です。**value**はdelimiter、escape、基数などを解釈した意味上の値です。この二つは同じとは限りません。

| source | lexemeの考え方 | valueの考え方 |
| --- | --- | --- |
| `0xff` | `0xff`という綴り | 整数255 |
| `r"C:\tmp"` | `r`とquoteを含む綴り | delimiterを除いた文字列 |
| `"a\n"` | backslashと`n`を含む綴り | 改行を含む文字列 |

この区別があるため、formatterや診断は入力表記を参照し、型検査や実行系は意味値を参照できます。JSONで表示した際にはbackslashが再びescapeされることがあるため、画面上の見た目だけでlexemeとvalueが同じだと判断しないようにします。

### metadataを消すと、どこまで波及するか

`literal`のmetadataは、構文解析が成功した後も意味を持ち得ます。現行sourceでは、lexerの`LiteralMetadata::String { kind }`がparser側の文字列種別へ渡ります。MIR lowerでも`StringKind::Raw`が`MirStringKind::Raw`に対応します。したがって、raw文字列と通常文字列をlexerで同じmetadataへ潰す変更は、parserだけで閉じません。

整数の`IntBase`も同様です。計算用の数値だけを考えれば基数を捨てられる場面はありますが、入力表記の再現、診断、後段metadataのconsumerを先に確認する必要があります。ここでの原則は、「今見ているconsumerが使っていない」ことと「契約から削除してよい」ことを同一視しない、というものです。

変更時には少なくとも次を検索します。

1. `TokenKind`または`LiteralMetadata`を生成するlexer側。
2. そのvariantを受理・変換するparser側。
3. AST、型付きAST、MIRへ情報を引き継ぐlowering側。
4. 字句列JSONや診断など、直列化された形を読むconsumer。
5. 分類とmetadataを固定するtest。

`compiler/frontend/tests/lexer_token_coverage.rs`は、大小識別子、整数基数、三種類の文字列、演算子などを個別のassertionで固定しています。test件数だけでなく、「どのfieldを比較しているか」を読むと、契約の固定点が分かります。

### 最小例を分類表として読み直す

V01の最小例には、lexer/parser境界の代表的な語彙がまとまっています。module pathには大文字識別子とdot、`use std.errors`には小文字識別子が現れます。bindingでは`KeywordLet`、`Assign`、二種類の文字列metadataを確認できます。関数には`KeywordFn`、括弧、arrow、返却型、brace、二項演算子が現れます。

この例で確認する要点は、tokenの個数ではありません。同じ短い入力について、次の四問に答えられることです。

- 構文上の分類はどれですか。
- 元の綴りが必要なら、どこに残りますか。
- リテラル固有の判断は、どこに残りますか。
- parserはその判断をどのAST情報へ移しますか。

`Token`は文字列を細かく切った結果ではなく、字句解析器が確定した分類・位置・表記・補助情報の組です。次節では、この契約を実際に生産するlexerのmain loopを追います。

<a id="lexer-walkthrough"></a>

## 6. lexerのloopを読む

<!-- walkthrough -->

前節では、`Token`が分類・位置・入力表記・リテラル情報を運ぶ契約だと確認しました。ここでは、その契約を一件ずつ生産する`compiler/syntax/src/lexer/mod.rs`の`lex_source_with_options`を読みます。

長い`match`の全variantを追う前に、loopが守る三つの約束に注目します。

1. 読み終えた位置を必ず前へ進めます。
2. 部分文字列内の相対位置を、ソース全体の絶対位置へ戻します。
3. 認識できない入力があっても、字句列と診断を可能な範囲で返します。

### 入口と出口

入力は借用した`&str`と`LexerOptions`、出力は所有する`LexOutput`です。`LexOutput`には`tokens`だけでなく`errors`と`warnings`があります。そのため、回復可能な未知tokenやUnicode警告があっても、認識できた字句列を同時に返せます。最初のerrorで全結果を失う`Result<Vec<Token>, Error>`とは異なる境界です。

中心の形を縮約すると、次のように読めます。

```rust
let mut offset = 0usize;
while offset < text.len() {
    let skipped = consume_skippable(&text[offset..]);
    if skipped.consumed > 0 {
        offset += skipped.consumed;
        continue;
    }

    let mut lexer = RawToken::lexer(&text[offset..]);
    let Some(result) = lexer.next() else { break };
    let range = lexer.span();
    let span = Span::new(
        (offset + range.start) as u32,
        (offset + range.end) as u32,
    );
    let consumed = range.end.max(1);

    // resultを公開Tokenまたは診断へ変換する
    offset += consumed;
}
```

これは責務を示す縮約です。実装には、閉じていないblock commentの診断や、各`RawToken`を変換する分岐もあります。

### 空白とcommentも「消える前に進む」

空白とcommentは、`consume_skippable`が現在位置からまとめて消費します。通常の字句列には積みませんが、`offset`は消費したバイト数だけ進みます。つまり、parserに不要なtriviaを除いても、その後のtokenのspanは元ソース上の位置を保ちます。

閉じていないblock commentを見つけた場合は、comment開始位置からソース末尾までのspanを持つfatal errorを追加します。同時に末尾まで消費するため、同じcommentを繰り返し診断しません。「字句列へ残さない」ことと「位置や異常を捨てる」ことは別です。

### 相対rangeを絶対spanへ戻す

`RawToken::lexer`へ渡すのはソース全体ではなく、`&text[offset..]`というsuffixです。そのため、`lexer.span()`が返す`range`はsuffix先頭からの相対rangeです。公開する`Span`を作る際は、`offset + range.start`と`offset + range.end`でソース全体の絶対位置へ戻します。

```text
source全体:  [-------------------------------)
                    ^ offset = 12
suffix:             [-------------------------)
RawToken range:          [2..5)
absolute Span:           [14..17)
```

この加算を忘れると、二つ目以降のtokenがソース先頭付近を指します。字句分類が正しくても、誤った位置が診断、fix-it、AST span、MIR debug情報へと連鎖します。`offset`は「次に読む位置」であると同時に、「相対rangeを絶対rangeへ戻す基準」です。

### 一回ごとに前進する不変条件

`consumed = range.end.max(1)`は、rangeが空でも最低1バイト進める防御です。通常のtokenは1バイト以上を消費しますが、異常入力の処理で0のままなら、loopは同じsuffixを読み続けます。

この「各反復で終了するか、入力位置が前へ進む」という約束を、ここでは**前進不変条件**と呼びます。`max(1)`だけで完全なUnicode回復を保証するわけではありません。UTF-8の途中を指さないことや、適切な診断を返すことは別の検証対象です。それでも無限loopを避ける最後の防御として意味があります。

### `RawToken`から公開`Token`へ

大きな`match`は、機械的な一覧ではなく、情報量の違いで分けると読めます。

| 入力分類 | 主な変換 | 付加する情報 |
| --- | --- | --- |
| keyword | `push_keyword` | kindと既知の綴り |
| punctuation | `Token::new` | kindとspan |
| identifier | `push_identifier_token` | 正規化したlexeme、大小分類、Unicode診断 |
| literal | `Token::with_literal` | lexeme、基数または文字列種別 |
| 未知入力 | `Unknown` tokenとerror | 認識できなかったspanと綴り |

識別子では、profileとlocaleに応じた準備を行います。大文字開始なら`UpperIdentifier`、それ以外なら`Identifier`という単純な分岐だけではなく、ASCII互換profileや紛らわしい文字の警告も関係します。詳細はlexer分冊で扱いますが、V01では「字句分類と診断収集が同じ走査で起きる」ことを押さえます。

raw文字列と複数行文字列は、ともに公開kindが`StringLiteral`です。ただし、`LiteralMetadata::String`の`kind`へ差を残します。V01の固定traceでは、それぞれのabsolute spanも元ソース位置と一致します。前節で見たtoken契約が、このloopで実際に作られています。

### 変更時に確認する五点

lexerへtokenを追加するときは、正常入力の一件だけでは十分ではありません。

- delimiterの終端と、閉じていない入力の診断。
- suffix相対rangeからabsolute spanへの変換。
- 未知・異常入力でも前進すること。
- identifier profileごとのerrorとwarning。
- parser側の期待token集合と、新しい`TokenKind`のconsumer。

`lexer_token_coverage`は基数、文字列種別、大小識別子、演算子などの基本契約を固定します。新token固有の境界値は、これとは別に追加する必要があります。

lexerの出口には、完全または部分的な字句列と診断が残ります。次節では、parserがこの字句列を木へ変えながら、失敗位置と期待tokenをどのように残すかを追います。

<a id="ast-contract"></a>
<a id="parser-walkthrough"></a>

## 7. parserはtoken列を木へ変え、失敗の文脈も残す

<!-- walkthrough -->

lexerの出力は、分類済みのtoken列と診断でした。parserは、その並びを宣言・式・型などの入れ子構造へ変えます。ただし、仕事は「成功ならAST、失敗ならerror文字列」を返すだけではありません。認識できた部分、失敗位置、期待したtoken、回復したかどうかも後段へ残します。

通常の入口は`compiler/syntax/src/parser/mod.rs`の`ParserDriver::parse_with_options_and_run_config`です。この関数は`parse_with_options`が返す`ParsedModule`を、公開用の`ParseResult<Module>`へ整えます。中心処理を読むときは、次の四段階に分けます。

1. lexer診断とtoken列全体の検査を集約します。
2. prefixと残りのmodule本体を構文解析します。
3. 構文errorから回復情報を作ります。
4. 得られたASTを正規化し、追加診断を集めます。

### grammarを動かす前の診断

`parse_with_options`は`LexerOptions`を作り、`lex_source_with_options`を呼びます。返った`tokens`、`errors`、`warnings`を分解し、lexer errorを`FrontendDiagnostic`へ変換して`DiagnosticBuilder`へ入れます。

さらに、missing handle、予約済み識別子、不正な文字literalなど、token列全体から分かる診断を追加します。この時点では、まだmodule grammarを走らせていません。利用者からは「parser診断」という一つの出力面に見えても、内部では字句認識、token列検査、grammar解析という複数の生成元があります。

### ASTとerrorを同時に受け取る

中心部分は次のように読めます。

```rust
let (ast, parse_errors, legacy_error, trace_events, parser_diagnostics) =
    parse_tokens(&tokens, source, &streaming_state);

for (span, formatted) in parse_errors {
    streaming_recover.record(span, formatted, &mut diagnostics);
}

let mut diagnostics = diagnostics.into_vec();
diagnostics.extend(parser_diagnostics);
```

`parse_tokens`は、token kindとbyte rangeの組をChumskyのstreamへ渡し、`parse_recovery`を呼びます。戻り値には`Option<Module>`と複数のerrorが同時に含まれ得ます。

ここでの**recovery**は、errorを無視して成功とみなすことではありません。errorを記録したうえで同期できる地点まで進み、残りから可能な範囲のASTや追加診断を得る処理です。IDEでは一文字の欠落だけでファイル全体のsymbol情報が消える事態を減らせます。一方、CLIではerror診断が残る限りMIR公開Gateを通りません。内部で木を回復できたことと、入力プログラムを成功成果物として公開できることは別です。

### prefixとmodule本体の分担

`parse_tokens`は最初に`parse_top_level_prefix(tokens)`を呼び、module headerと`use`を読みます。その後、prefixが消費した位置より後ろのtokenだけを`module_parser`へ渡します。ASTが得られたら、headerとusesをmoduleへ戻します。

```text
token列
├─ prefix parser: module header / use
└─ module parser: 宣言 / 関数 / module直下の式
       ↓
   一つのModuleへ再結合
```

V01の最小例で`module Spec...`と`use std.errors`が最終的な`Module`へ入るのは、この再結合によります。prefix側のtrace eventもmodule側のeventへ連結されます。単一の巨大grammarだけで全入力を処理している、と決めつけないことが大切です。

### ASTはソース全文の複製ではない

最小例の`parser::ast::Module`は、header、uses、effects、functions、active patterns、decls、module直下のexprsなどを所有します。module-level `let`は値宣言として`decls`側に入り、`main`は`functions`へ入ります。

ASTを**抽象構文木**と呼ぶのは、ソースの全文字を保存するのではなく、意味解析に必要な構造へ抽象化するからです。括弧やコンマは木の入れ子や要素区切りへ吸収され、commentや空白は通常ASTへ残りません。それでも各nodeのspanから元ソースへ戻れます。triviaを含む忠実な再現を主目的にするCSTとは役割が異なります。

この時点の`Expr`はkindとspanを持ちますが、すべての式の確定型は持ちません。返却注釈の`Str`というsyntaxは残せても、`raw_path + " | "`の各二項式が最終的に何型かを確定するのはtypecheckです。parserとtypecheckの境界は、「形を作ったか」と「意味を解決したか」で分けられます。

### grammar後の正規化

ASTが得られた後も処理は終わりません。`normalize_nested_match_arms`と`normalize_string_interpolations`が木を整えます。さらにeffect/handler、intrinsic attribute、module直下の式などの診断を集めます。fatalな正規化診断があれば、`ast`を`None`へ戻す場合もあります。

したがって、公開ASTはgrammar combinatorが最初に返した生の木と常に同一ではありません。複数の表記を後段が扱いやすい形へ寄せ、追加の構文契約を検査した結果です。

### 失敗を構造化して残す

閉じ括弧を欠くX0006では、CLIはexit 1と`parser.syntax.expected_tokens`を返します。診断には期待tokenの要約と候補が残ります。「parse failed」という一文にとどまらず、どの位置で何を期待したかを構造化しているため、human表示だけでなくLSP投影にも利用できます。

parserの変更を確認するときは、次を別々にassertします。

- 成功入力のAST構造。
- 失敗入力の期待tokenとspan。
- `recovered`と部分ASTの有無。
- CLIの終了コードとMIR非公開。
- LSPへ変換したrange。

`result.value.is_some()`だけでは、必要な診断を消した退行やspanのずれを検出できません。次節では、回復されたかもしれないASTを受け取るtypecheckが、型以外にどの意味情報を確定するかを概観します。

<a id="type-environment"></a>
<a id="constraint-contract"></a>

## 8. 型検査は「型を一個求める関数」ではない

parserが作ったASTには、識別子と構文上の型注釈があります。しかし、すべての式の意味が確定したわけではありません。`raw_path + " | " + multiline`の`+`についても、operandの型、演算の意味、結果型を決める必要があります。

`TypecheckDriver`が大きいのは、単一のunificationを呼ぶ関数ではないからです。名前解決、型constraint、effectやcapabilityの検査、型付きAST、MIR候補、診断をmodule単位で統括します。この節では、次節のdriver walkthroughに備えて四つの用語を整理します。

### 型環境――名前を意味へ結び付ける文脈

**型環境**は、名前から型または型schemeへの対応を保持します。`raw_path`という文字列だけでは、その名前がmodule bindingの`Str`なのか、別scopeの値なのか分かりません。scopeへ入ればlocal bindingを追加し、出れば外側の環境へ戻ります。stdlibの型や既知の値も、適切な段階で環境へ登録します。

型環境は単なる全体辞書ではありません。同じ綴りでもscopeによって参照先が変わるため、「現在どの文脈にいるか」を含みます。識別子式を型付けするには、まず名前がどのbindingを指すかを解決する必要があります。

### 型変数・constraint・unification

**型変数**は、まだ具体型が決まっていない位置を表す記号です。注釈のないidentity関数なら、引数と返り値が同じ型だと分かっても、それが`Int`か`Str`かは呼出し文脈が分かるまで決まらない場合があります。

**constraint**は、型同士が満たすべき関係です。最も基本的な例は「二つの型が等しい」という関係です。**unification**は、そのconstraintを満たす代入を探します。型変数`'a`と`Str`が等しいなら、substitutionへ`'a -> Str`を入れます。

```text
未知の型 'a
   + constraint: 'a = Str
   ↓ unify
substitution: 'a ↦ Str
```

ただし、すべてのtype errorがunification failureではありません。`if`のconditionは`Bool`であるという言語規則、unsafe operationに必要なeffectやannotation、target設定、capability stageなども検査します。同じ「型検査の失敗」でも、利用者へ示す意味と修正方法は異なります。`TypecheckReport::violations`は、それらを一種類の文字列へ潰さず保持します。

### Typed AST――後段が使う確定情報

**Typed AST**は、ASTの形へ型と解決情報を付けたfrontend内部表現です。現行の`TypedExpr`は`span`、`kind`、`ty`に加え、`std_api_id`、`runtime_call_id`、`dict_ref_ids`を持ちます。

| 情報 | 後段から見た役割 |
| --- | --- |
| `ty` | 式の確定型を再推論せずに参照する |
| `std_api_id` | 標準APIを安定識別子で追う |
| `runtime_call_id` | compiler内部runtime operationを識別する |
| `dict_ref_ids` | traitなどの辞書参照を追う |
| `span` | 確定した意味を元ソース位置へ戻す |

後段のMIR loweringは、元ASTとsolverの一時stateを最初から組み合わせ直さず、型付きnodeを読めます。型検査の成果は「各式の型一覧」だけではなく、後段が必要とする解決済みの意味情報です。

### 増える情報と、捨てる一時状態

型検査ではASTより情報が増えますが、推論中のすべてを永久保存するわけではありません。solverのworklistや型変数生成器は、処理を進めるための一時状態です。一部をdebug情報へ残す場合があっても、共有MIRの意味契約そのものではありません。

ここでの変換目標は、内部状態を丸ごと複製することではありません。後段が必要とする意味を安定した所有値へ確定し、違反があれば診断とstatusへ残すことです。現行の`TypecheckReport`は`Success`、`Partial`、`Failed`などの状態を持ち、`can_publish_mir()`はstatusとviolationsを合わせてfail-closedに判断します。

この概観を踏まえると、次節の長い`TypecheckDriver::infer_module`を、単なる関数一覧ではなく次の流れで読めます。

```text
環境を準備する
→ 宣言を登録する
→ 式からconstraintと解決情報を集める
→ constraintを解く
→ 違反を整理する
→ Typed ASTとMIR候補を組み立てる
```

次節では、この流れを現行driverの入口から出口まで具体的に追います。

<a id="typecheck-walkthrough"></a>

## 9. typecheck driverを入口から出口まで追う

<!-- walkthrough -->

前節では、型環境、constraint、unification、Typed ASTという語彙を整理しました。ここでは`compiler/analysis/src/typeck/driver.rs`の`TypecheckDriver::infer_module`を、処理の順序に沿って読みます。長いdriverを理解する鍵は、個々の検査名を暗記することではありません。次の五段階で、「いつ何が準備され、どの成果物へ確定するか」を追うことです。

1. ASTの有無とfeature gateを確認します。
2. module全体を読むための環境を先に準備します。
3. 宣言・式を型付けし、constraintと違反を集めます。
4. substitutionの適用と横断検査の結果を最終成果物へ反映します。
5. Typed ASTからMIR候補とreportを組み立てます。

### ASTがない場合もreportで返す

公開入口`infer_module`は`Option<&Module>`を受けます。`Some(module)`ならtrait default methodを展開してprivateな`infer_module_from_ast`へ進みます。`None`ならpanicせず、`ast_unavailable` violationと`Failed` statusを持つ`TypecheckReport`を返します。

ただし、現行CLIの通常経路ではASTがある場合だけ`infer_module`を呼び、ASTがなければ`TypecheckReport::default()`を使います。したがって、`infer_module(None)`は公開関数自身のfail-closed契約であり、通常CLIが必ず通る経路ではありません。関数の能力と現在の呼出し方を分けて読みます。

`infer_module_from_ast`はmetrics、function summary、violations、空の`TypedModule`、constraint群、default argument情報などを準備します。experimental effectsが無効なのに該当syntaxがあれば、ここで早期returnします。その場合もreportの全fieldを返し、MIRはdefaultです。未対応syntaxを後段の偶発的なunknown nodeにせず、意味解析の入口で明示的なviolationへ変えています。

### bodyより先に環境を準備する

次にsolver、型変数生成器、module型環境を作ります。代表的な初期化は次の順です。

```rust
let mut solver = ConstraintSolver::new();
let mut var_gen = TypeVarGen::default();
let mut module_env = TypeEnv::new();

stdlib_surface::types::apply_prelude_types(&mut module_env);
register_prelude_value_bindings(&mut module_env, &mut var_gen);
register_use_imported_bindings(module, &mut module_env);
register_type_decls(&module.decls, &mut module_env);
register_module_functions(
    &module.functions,
    &mut module_env,
    &mut var_gen,
    &mut violations,
);
```

これは単なる初期化一覧ではありません。function bodyを推論する前に、prelude、import、型宣言、module functionのsignatureを環境へ登録します。後で定義されたfunctionを前から参照する場合や、再帰的な参照を扱う場合にも、bodyへ入った時点で名前とsignatureを引ける必要があるからです。

```text
宣言を見つけるたびにbodyを即時評価する
    ではなく
moduleの名前とsignatureを先に登録する
→ 各bodyを共通のmodule環境から推論する
```

逐次interpreterのように「上から実行した時点で見えている値」だけを扱う設計とは異なります。

### `InferState`は作業文脈であり成果物ではない

driverはfunction、active pattern、conductor、actor spec、extern、module bindingなどを処理し、型付き要素を`TypedModule`へ積みます。各functionやmodule-level expressionを推論するときは環境をcloneし、必要な可変参照を`InferState`へ束ねます。

`InferState`には、環境、型変数生成器、solver、constraint列、metrics、violations、辞書参照の下書き、function文脈、loop文脈などが入ります。再帰的な`infer_expr_with_state`へ渡す作業用contextであり、そのまま直列化する最終成果物ではありません。

この区別は変更時に役立ちます。

| 種類 | 代表例 | 寿命 |
| --- | --- | --- |
| 推論を進める一時状態 | worklist、型変数生成器、現在scope | driver実行中 |
| 後段へ渡す確定情報 | Typed AST、constraints、violations、MIR候補 | `TypecheckReport`以後 |

一時状態を残さないことは、情報を誤って失うことと同じではありません。後段が必要とする意味だけを、安定した所有値へ移します。

### 最小例でconstraintの発生を見る

V01の最小例では、module binding `raw_path`と`multiline`のliteralがそれぞれ`Str`になります。`main`内のidentifier参照は、型環境からそのbindingの型を得ます。二つの`+`はoperandとresultに関するconstraintを生み、body末尾の型はreturn annotationの`Str`と整合する必要があります。

```text
raw_path: Str ─┐
               ├─ (+) → Str ─┐
" | ": Str ───┘              ├─ (+) → Str
multiline: Str ───────────────┘
                               = return annotation Str
```

substitutionを最終的に適用すると、identifier、literal、binary、blockの各`TypedExpr`へ`Str`が記録されます。根だけに一つの型を付けるのではなく、後段が各nodeを独立して読める形にします。

### 型を解いた後の横断検査

constraintを解けばdriverが終わるわけではありません。iterator stage、unsafe audit effect、capability、extern contract、varargs、spec/runtime、native escape hatchなどの横断規則を検査します。辞書参照の下書きへ最終substitutionを適用し、Typed ASTへ反映します。must-await violationなども集めます。

これらをすべて「unification failure」と呼ぶと、利用者が直すべき規則を説明できません。型構造の等式、feature gate、capability、実行targetの契約は、同じreportへ集約されても異なる検査です。

### MIR候補とreportを組み立てる

driver終盤では、Typed ASTからMIR候補を作ります。

```rust
let mut mir_module = mir::MirModule::from_typed_module(&typed_module);
if !newtype_map.is_empty() {
    apply_newtype_map_to_mir(&mut mir_module, &newtype_map);
}
mir_module.impls = impls;
mir_module.impl_registry_duplicates = impl_registry_duplicates;
mir_module.impl_registry_unresolved = impl_registry_unresolved;
populate_qualified_call_candidates(&mut mir_module);
```

`from_typed_module`だけでMIRの組み立てが完結していない点に注意します。直後にnewtype map、impl registry、qualified call候補を補います。MIR fieldを変更するときはconstructorだけでなく、driver側の後処理も確認する必要があります。

最終`TypecheckReport`はstatus、metrics、function summary、violations、Typed AST、MIRをまとめます。さらにconstraints、used impl、qualified call tableも持ちます。

CLIは同じreportから要求された成果物を投影します。そのため、Typed ASTとMIRを別々の型検査で再計算しません。

### 内部候補と外部公開を分ける

`compiler/frontend/tests/cli_examples/type_error.reml`では、`if`のconditionに整数を使うため、`Bool`を要求する`E7006`が生じます。固定traceではCLIがexit 1になり、指定したMIR fileは作られませんでした。

これは「内部でMIR値が一度も組み立てられない」という主張ではありません。driverはreportを構成する途中で候補を作り得ます。外部から保証されるのは、`TypecheckReport::can_publish_mir()`とCLI側の診断Gateを満たさなければ、成功成果物として`--emit-mir`先へ公開しないことです。

ここまでで、typecheck driverを環境準備からreportまで一巡できました。次節では、その主要成果物の一つであるTyped ASTを開き、「ASTから何が増え、何がまだfrontend内部に留まるか」を確認します。

<a id="typed-ast-contract"></a>

## 10. Typed ASTは何を確定しているか

<!-- walkthrough -->

typecheck driverは、ASTを読みながら型環境とsolverを使い、`TypedModule`を作りました。ここでは`compiler/analysis/src/semantics/typed.rs`を開き、Typed ASTが後段へ何を約束するかを確認します。

見る観点は三つです。

1. parser ASTに比べて、どの意味情報が増えますか。
2. sourceに書かれた情報と、推論で得た情報をどう区別しますか。
3. 再帰木を、そのまま共有MIRにしないのはなぜですか。

### moduleの分類を保ちながら型付き要素へ置き換える

`TypedModule`はfunction、active pattern、conductor、module binding、actor spec、extern、辞書参照、schemeなどを所有します。parserの`Module`と似たtop-level分類ですが、各要素は型検査済みの型へ置き換わっています。V01では`TypedFunction`、`TypedModuleBinding`、`TypedExpr`を中心に読みます。

`TypedFunction`はname、visibility、span、attribute、parameter、varargs、return type、return annotationなどを持ちます。ほかにasync/unsafe flag、body、辞書参照ID、scheme IDなどがあります。

`return_type`と`return_annotation`を分けるのは、推論結果とsourceに明記された契約を区別するためです。注釈のないfunctionでもreturn typeは求められますが、annotationは`None`になり得ます。

この差を残せば、後段は「最終型は何か」を読みつつ、診断や再表示では「利用者が明記したか」も判断できます。推論で同じ型になったからといって、source由来の有無まで潰しません。

### `TypedExpr`に増える五種類の情報

`TypedExpr`は次のfieldを1つのnodeにまとめます。

```rust
pub struct TypedExpr {
    pub span: Span,
    pub kind: TypedExprKind,
    pub ty: String,
    pub std_api_id: Option<StdApiId>,
    pub runtime_call_id: Option<RuntimeCallId>,
    pub dict_ref_ids: Vec<DictRefId>,
}
```

| field | 確定すること | 後段で避けられる再処理 |
| --- | --- | --- |
| `span` | 元ソースの範囲 | node位置の再探索 |
| `kind` | 型付き式の構造 | parser ASTの再解釈 |
| `ty` | 式の型 | solverの再実行 |
| `std_api_id` / `runtime_call_id` | 呼出し先の正準ID | 綴りやaliasからの再解決 |
| `dict_ref_ids` | 選択した辞書参照 | trait実装探索のやり直し |

**正準識別子**は、同じAPIをaliasやmethod syntaxで参照できる場合でも、compiler内部で一意に扱うためのIDです。source pathをそのままlink symbolへ変換すると、同じ操作が別名に見える場合があります。typecheckで解決したIDを後段へ渡せば、backend routeはsourceの綴りではなく確定した意味を基準にできます。

すべての式に各IDが付くわけではありません。単純な文字列binaryのように`None`となるfieldもあります。optionalであること自体が、「未実行」と「該当しない」を型の形で扱う境界です。

### 最小例をleafからrootまで読む

`TypedExprKind`はchildを`Box<TypedExpr>`や`Vec<TypedExpr>`として所有します。`Binary`はoperator、left、rightを持ち、`Block`はstatement列、optionalなtail、defer列を持ちます。V01の固定artifactで`main`のtailをleafから追うと、次の対応になります。

| node | span | type | 親との関係 |
| --- | --- | --- | --- |
| `raw_path` identifier | `[270, 278)` | `Str` | 内側binaryのleft |
| separator literal | `[281, 286)` | `Str` | 内側binaryのright |
| 内側binary | `[270, 286)` | `Str` | 外側binaryのleft |
| `multiline` identifier | `[289, 298)` | `Str` | 外側binaryのright |
| 外側binary | `[270, 298)` | `Str` | blockのtail |
| body block | `[266, 300)` | `Str` | function body |

親のspanはchildの範囲を包含し、型は各nodeで明示されます。MIR loweringはこの木をborrowし、型やspanを再推論せずに別表現へ移せます。

module bindingもname/typeだけの表ではありません。`TypedModuleBinding`はname、definition span、mutable flag、type、型付きvalue expressionを持ちます。`raw_path`と`multiline`の値は文字列literalのkindとvalueを保持するため、module初期化をMIRへlowerするときにASTへ戻って推論し直しません。

### frontend内部の木と共有transportを分ける

Typed ASTは、frontend内部で再帰的な意味構造を読むのに適したRustの所有木です。一方、crateやprocessの境界で運ぶ形式には、実行順、参照方法、schema compatibilityを明示する必要があります。そこで、後段向けには式をID参照へ変えたMIRを別に作ります。

```text
Typed AST
  読みやすい再帰木
  frontend固有の豊富な型
  ↓ lowering
MIR
  IDで参照する式配列
  consumer向けの明示的な契約
```

ただし、現在の分離を理想化してはいけません。MIR moduleには`typed::DictRef`をcloneするfieldなど、frontendのtyped型を参照する箇所があります。「完全に独立した共有IR」だと断定せず、どの型が共有contractで、どの型がfrontend側に残るかをsourceで確認します。

### 所有権の変化を追う

変換列をRustの所有権で並べると、値の寿命が分かります。

| 段階 | 主な所有・借用 |
| --- | --- |
| CLI | source bufferを`Arc<str>`として所有 |
| lexer/parser | 呼出し中は`&str`を借用し、token/ASTは必要な文字列を所有 |
| typecheck | ASTを借用し、独立したTyped ASTを作る |
| MIR lowering | Typed ASTを借用し、独立した`MirModule`を作る |

この境界により、CLIはsource bufferを診断とdebug情報に使い続けながら、AST、Typed AST、MIRを同じrunから別の成果物としてserializeできます。parserは所有するASTをnormalizationで変更しますが、typecheckは入力ASTを破壊してTyped ASTへ変えるのではなく、別の所有値を作ります。

cloneがあるだけで非効率と断定はできません。短い型labelと巨大なsource全文では影響が異なり、頻度も測定が必要です。V01ではownership boundaryを確認しただけで、allocation profileは測っていません。最適化を提案する場合は、大規模なmoduleでallocationを測り、借用寿命を複雑にする代償と比較します。

Typed ASTが確定するのは、後段が意味を再解決せずに使うための型・ID・辞書参照・source位置です。次節では、この所有木をMIRの式ID配列へ変えるloweringを追います。

<a id="mir-lowering-walkthrough"></a>

## 11. treeをMIRの式ID配列へlowerする

<!-- walkthrough -->

**lowering**は、ある表現から、後段の処理に適した別の表現へ意味を保って変換することです。必ずしも機械語へ近づける処理とは限りません。ここで扱う`compiler/analysis/src/semantics/mir.rs`のloweringは、型付き再帰木を、関数ごとに式IDで参照する配列へ変えます。文字列連結をCPU instructionへ変えるのは、さらに後段の責務です。

この節では、次の三つを追います。

1. 再帰木をどの順で式配列へ積みますか。
2. 式IDは何を保証し、何を保証しませんか。
3. module直下のbindingを、なぜ隠しfunctionへ変えますか。

### moduleからfunction単位のloweringへ

入口は`MirModule::from_typed_module`です。typed functionごとに`lower_function`を呼び、`MirFunction`とqualified call mapを集めます。次にmodule bindingを隠しfunctionへ変換し、必要ならmodule init functionを作ります。active pattern、conductor、extern、辞書参照などもMIR fieldへ投影し、schema、producer、target contractを設定します。

`lower_function`は`MirExprBuilder`をfunction nameで初期化し、bodyをlowerしてroot expression IDを得ます。parameterとreturn typeは`normalize_mir_type_label`を通します。完成した`MirFunction`は、Typed ASTのbodyを直接持たず、root IDと`exprs` vectorを持ちます。

```rust
let mut builder = MirExprBuilder::new(function.name.clone());
let body = builder.lower_expr(&function.body);
let (exprs, qualified_calls) = builder.finish();

let mir_function = MirFunction {
    name: function.name.clone(),
    body,
    exprs,
    return_type: normalize_mir_type_label(&function.return_type),
    // params, flags, span, dict refs ...
};
```

これは構造を示す抜粋です。実際のfunctionにはparameter、flag、span、辞書参照なども投影されます。

### childを先に積むpost-order

`MirExprBuilder::lower_expr`は`TypedExprKind`をmatchし、childを再帰的にlowerしてから現在のnodeをvectorへ積みます。binaryならleftとrightを先にlowerし、そのIDを`MirExprKind::Binary`へ入れます。blockならstatement、tail、deferをlowerし、現在のblockのnodeを最後に作ります。

この順序を**post-order**と呼びます。parentを積む時点で、参照するchild IDはすでに同じvector内にあります。

```text
Typed tree             lowerする順序
    block (5)          raw_path       → id 0
      │                " | "          → id 1
    binary (4)         inner binary   → id 2
    ├─ binary (2)      multiline      → id 3
    │  ├─ raw_path     outer binary   → id 4
    │  └─ " | "        block          → id 5
    └─ multiline
```

### 最小例のIDを参照として読む

V01の固定MIRでは、`main.body`が式ID 5です。式5はtail 4を持つblock、式4はleft 2/right 3のbinary、式2はleft 0/right 1のbinaryです。

```mermaid
flowchart TD
    B5["id 5: block tail=4"] --> B4["id 4: binary left=2 right=3"]
    B4 --> B2["id 2: binary left=0 right=1"]
    B2 --> B0["id 0: identifier raw_path"]
    B2 --> B1["id 1: literal ' | '"]
    B4 --> B3["id 3: identifier multiline"]
```

IDはmodule全体の通し番号ではなく、各functionの`exprs` vector内のindexとして読みます。module binding用の隠しfunctionは独自のvectorを持つため、そこでもID 0を使えます。JSONを読む際は、まずfunctionを決め、そのfunctionの`body`から同じ`exprs`内を辿ります。

### 配列化で得るものと失わないもの

式配列には次の利点があります。

- JSONで再帰objectを深くnestせず、各nodeを一度だけserializeできます。
- backendはchild IDから、すでに処理した値を参照できます。
- debug情報や解析結果を式IDへ結び付けられます。
- breakpointやtraceが「どの式か」を数値で指せます。

一方、式IDが版を越えて永続的にstableだとは限りません。lowering順を変えたり、新しいnodeを途中へ挿入したりすると、同じsourceでも後続のIDがずれます。source-level identityを追うには、span、symbol、debug locationなども必要です。

したがって、snapshot testでIDの完全一致が崩れた場合でも、必ずしも意味が変わったとは限りません。逆に、配列の参照整合性だけが合っても、spanや正準API IDを落としていれば意味保存は不十分です。IDを便利な参照keyとして使うことと、外部永続APIにすることは分けます。

`MirExprBuilder`はkindだけでなく、`ty`、span、辞書参照ID、正準API/runtime IDをMIR nodeへ運び、qualified call情報も集めます。後段はsource spellingから呼出しの意味を再解決せず、Typed ASTで確定した情報を利用できます。

### module bindingを隠しfunctionへ変える

最小例の`raw_path`と`multiline`は、sourceではmodule直下の`let`です。Typed ASTでは`module_bindings`に入ります。MIR loweringは各bindingのvalue expressionをbodyとする`__reml_module_binding__<name>`形式の隠しfunctionを作ります。さらにbinding metadataへname、span、type、function nameを残します。

全bindingを初期化する必要があれば、`__reml_module_init`も作ります。このfunctionは各binding functionを順に0引数で呼び、最後にUnitを返すblockをbodyにします。

```text
source module bindings
  raw_path = ...
  multiline = ...
        ↓
__reml_module_binding__raw_path()
__reml_module_binding__multiline()
        ↓ ordered calls
__reml_module_init()
```

この変換により、consumerはmodule-level value専用の別のevaluatorを持たず、既存のfunction実行モデルで初期値を評価できます。bindingのsource spanとtypeはmetadataへ残るため、単なるanonymous functionになって情報が消えるわけではありません。

固定MIRには二つのbinding function、module init、sourceの`main`があり、合計4つのfunctionになります。sourceのfunction数とMIRのfunction数が同じだと仮定すると誤読します。また、initはbindings vectorの順にcallを作るため、順序は実行時の意味へ影響し得ます。依存関係やlazy/eager semanticsの詳細は後続分冊で扱いますが、変更時には隠しfunction名だけでなく初期化順と起動側consumerも確認します。

ここまでで、Typed ASTの所有木が、型・span・正準IDを保った式参照配列へ変わる過程を追えました。次節では、生成された`MirModule`をfrontendとbackendの間で運ぶ共有envelopeとして読みます。

<a id="shared-mir-envelope"></a>

## 12. shared MIRはproducerとconsumerの約束である

<!-- walkthrough -->

frontendの`MirModule`はserializeでき、JSON成果物になります。しかし、「JSONとして読める」だけでは共有契約として十分ではありません。consumerは、schemaのfamily/version、生成者、想定target、式variant、正準operation identityを自分が理解できるか判断する必要があります。

この節では、`compiler/mir/src/lib.rs`を中心に次の三層に分けて整理します。

1. envelope headerは「どの契約の成果物か」を示します。
2. wire型は「どのfieldとvariantを運ぶか」を固定します。
3. 正準IDとroute coverageは「同じoperationを各層で同じ名前として扱うこと」を固定します。

### schema・producer・targetの三つを分ける

現行契約は定数として明示されています。

```rust
pub const MIR_SCHEMA_FAMILY: &str = "frontend-mir";
pub const MIR_SCHEMA_VERSION: &str = "frontend-mir/0.2";
pub const MIR_PRODUCER_NAME: &str = "reml-frontend";
pub const MIR_TARGET_CONTRACT_NAME: &str = "reml-backend-mir";
pub const MIR_TARGET_CONTRACT_VERSION: &str = "0.2";
```

| 要素 | 答える問い |
| --- | --- |
| schema family/version | データの構造と意味を理解できますか |
| producer | 誰が、どのversionで生成しましたか |
| target contract | どのconsumer向け契約を想定していますか |

同じ文字列へまとめないのは、変更理由が異なるからです。frontend crateのversionが変わってもwire schemaが同じ場合があります。反対に、同じproducer名でもschemaの意味を変えるなら、consumer側の互換判定が必要です。

`MirEnvelopeHeader`はschema version、producer、target contract、module、diagnostic metadataを持ちます。serde defaultにより、欠けたfieldを`None`や空mapとしてdecodeできる場合があります。しかし、decodeできることとcompatibleであることは別です。

### decode後にfail-closedで互換判定する

`compatibility()`は`classify_mir_schema_version`を呼びます。missingやmalformedをinvalid、別familyやold/future versionをunsupportedとして拒否します。現行policyは「同じmajorなら将来minorもたぶん読める」と推測せず、`frontend-mir/0.2`への完全一致を要求します。

**fail-closed**は、未知の状態を暗黙に成功扱いせず、安全側に倒して拒否する方針です。future minorを無条件に受け入れると、consumerが知らないvariantや、意味が変わったfieldを誤って解釈する可能性があります。

固定trace X0003では、schemaだけを0.2から0.3へ変えたMIRをbackendへ渡しました。backendはpayload loweringへ進む前に`backend.mir.schema_version.unsupported`とexit 2で終了し、LLVM IRを作りませんでした。この失敗はsource parseやtypecheckの失敗ではなく、consumer入口の互換Gateによる拒否です。

### wire型はtransportする意味を固定する

contracts crateの`MirWireExpr`と`MirWireExprKind`は、frontend/backendで共有する式envelopeを定義します。各wire expressionはID、optional span、type、optionalな標準API ID・runtime call ID、tag付きkindを持ちます。kindにはbinary、block、call、if/while、effect、async、unsafe、nativeなどがあります。

frontend内部の`MirExpr`をそのまま別crateへ漏らさず、shared typeへprojectionすることで、serde tagとfieldを一か所へ固定します。producerとconsumerが別々に「似たJSON」を定義するより、field欠落やtagの綴り違いを検出しやすくなります。

wire型に実際のraw pointerやruntime resourceが入るわけではありません。native operandのsignedness、pointer mutability、aggregate pass modeなどをデータとして運びます。unsafe operationの契約をtransportできることは、そのoperationの実行が安全だという証明ではありません。ここでの保証は、consumerが判断するための情報を失わず運ぶことです。

### 正準operation identityをsourceからconsumerまで保つ

版同期追補で追加された具体例を、ここへ統合します。次の12 routeは、`compiler/contracts/data/stdlib_route_coverage.json`で同じsource pathを軸に追跡されています。

- `std.tools.test.assert_snapshot`、`table_test`、`fuzz_bytes`
- `std.errors.diagnostic.builder`、`std.system.diagnostics.emit`
- `std.tools.lsp`のposition、range、diagnostic、publish encoding関連7 route

coverageの各行は、frontend、MIR interpreter、runtime、LLVMのavailabilityと証拠を分けます。`validate_coverage`は12行という件数だけでなく、重複、canonical manifestへの所属、未監査layer、証拠path、owner、再開条件を検査します。

```text
source path
  std.tools.test.assert_snapshot
        ↓ typecheckで正準StdApiIdへ解決
shared MIR
  operation path + StdApiId
        ↓ consumerが一致を検証
interpreter dispatch
  同じ正準operation名
```

重要なのは、sourceの綴りを単に文字列として運ぶことではありません。`StdApiId`とoperation pathがcanonical manifest上で対応するかをconsumerも検証します。aliasや未知IDを既知の実装へ推測で丸めず、「frontendが受理した名前」と「interpreterがdispatchする名前」の一致をGateにします。

12 routeがすべて同じ実装状態だという意味ではありません。coverageはlayerごとの`Supported`、`Unsupported`、`NotAudited`を別fieldに持ちます。frontendで型検査できるからといって、MIR実行・runtime・LLVMでも利用可能だと外挿しないための台帳です。

この区別はコレクション操作でも同じです。公開MIRの選定範囲ではMap/Setと有限List起点Iterの一部を実行できますが、Vec、Table、Cell、Refや未選定操作は別のavailabilityです。MIR interpreterの`Supported`をAOT、JIT、Wasmへコピーしません。正準IDをwireへ保持できたことと、選択engineがそのoperationを実装したことは別契約です。

### 共有契約の変更は両側で検証する

shared MIRを変更するとき、frontendのunit testだけでは不十分です。少なくとも次を確認します。

- producerが新fieldまたはvariantを正しいschemaでemitします。
- contractsのdecodeとcompatibilityが現行形を受理します。
- interpreter/backendが意味を利用するか、明示的に拒否します。
- old/future/foreign schemaをpayload処理前に拒否します。
- operation pathと正準IDの不一致をfail-closedにします。

X0001はproducer成功、X0002はfrontendからbackendへのcurrent schema成功、X0003はfuture schema拒否を証明します。route coverage testは、選択した12 routeについてcanonical manifestと各layerの状態を照合します。成功例と拒否例が揃って初めて、Gateが存在するだけでなく機能していると判断できます。

次節では、frontendがMIRを公開してよい条件と、consumerがschema・operationを受理してよい条件を一つの失敗地図へまとめます。

## 13. artifact公開Gateと失敗をowner別に分ける

<!-- walkthrough -->

V01の最後のコードウォークスルーは、`run_frontend`の成果物公開へ戻ります。ここまでに、内部表現を生成することと、外部consumerへ成功成果物として渡すことを分けてきました。この節では、その区別を失敗のownerまで含めて整理します。

読む対象は二段のGateです。

1. frontendは、parse/typecheck診断を見てMIRを公開してよいか判断します。
2. consumerは、受け取ったMIRのschema・正準operationを理解できるか判断します。

同じ「コンパイルできなかった」でも、どちらのGateで止まったかにより修正箇所が変わります。

### 現行のfrontend MIR公開条件

旧稿は`diagnostics_entries.is_empty()`をMIR emit条件としていましたが、現行sourceとは一致しません。現在の`run_frontend`は、diagnostic filterとaudit policyを適用する前に`can_publish_mir`を計算します。

```rust
let unfiltered_exit_code = determine_exit_code(&diagnostics_entries);
let warning_is_failure =
    args.fail_on_warning && diagnostics_have_warnings(&diagnostics_entries);
let can_publish_mir = !parse_only
    && typeck_report.can_publish_mir()
    && !diagnostics_have_errors(&diagnostics_entries)
    && !warning_is_failure;

// この後で表示用filter / audit policyを適用する

if let Some(path) = &args.emit_mir {
    if can_publish_mir {
        write_json_file(path, &artifacts.mir)?;
    }
}
```

したがって、公開条件は次の四点です。

- parse-onlyではないこと。
- `TypecheckReport`がMIR公開可能であること。
- 集約済みの未filter診断にerrorがないこと。
- `--fail-on-warning`時にwarningがないこと。

warningが一件でもあれば常に非公開になるわけではありません。また、表示filterでerrorを隠しても、MIRが公開可能へ変わるわけではありません。exit codeも`unfiltered_exit_code`を基準にするため、表示から消えた診断だけを見て成功判定を推測できません。

`--emit-mir`自体を指定していなければ、公開可能でもMIR fileは作りません。さらにAST、Typed AST、constraintsなどは別々の出力条件を持ちます。MIRのGateを、すべての成果物へ一般化しないようにします。

### 表示・終了・成果物を三面で観測する

CLIのfailure contractは、stdout/stderrだけでは確認できません。

| 観測面 | 確認するもの | 単独では分からないこと |
| --- | --- | --- |
| 表示 | diagnostic code、domain、message、span | filter前にも診断があったか |
| 終了 | process exit code | どのphaseが拒否したか |
| 成果物 | MIR/LLVM IRなどの有無とhash | 意図的非指定かGate拒否か |

integration testでは、未filter診断、表示結果、exit code、指定pathの有無を組み合わせます。stdoutにerrorが見えないことだけをassertすると、未検出、filter、audit drop、公開Gateのどこで状態が変わったかを区別できません。

### parse failure――形を確定できない

X0006の閉じ括弧欠落では、parserが`parser.syntax.expected_tokens`を作り、回復metadataをenvelopeへ残します。部分ASTが得られる場合があっても、parser errorは未filter診断に残ります。MIR公開条件を満たさず、CLIはexit 1になります。

ここでのownerはlexer/parserです。修正対象はsource構文、grammar、expected-token生成、recoveryなどです。typecheckやbackend schemaから調べ始める失敗ではありません。

### type failure――形はあるが意味契約を満たさない

`compiler/frontend/tests/cli_examples/type_error.reml`では、parserはfunctionと`if` expressionのASTを作れます。typecheckが整数conditionと必要な`Bool`の不一致を検出し、`E7006`を作ります。固定traceではexit 1、指定MIR pathは不在でした。

同じexit 1でも、diagnostic domainはtypeであり、ownerは型検査です。ASTがあることはTyped AST/MIRの公開可能性を保証しません。`TypecheckReport`が`Partial`または`Failed`なら`can_publish_mir()`はfalseです。

`?`による伝播も、危険なcandidateを一度backendへ渡してから拒否する設計ではありません。typecheckはoperand、最内のfunctionまたはlambda境界、outer container、`Result`のerror型を検査します。違反は`TypecheckReport`へ集約され、`can_publish_mir()`がfalseのままfrontend公開Gateへ届きます。

`docs/books/programming/examples/V05/boundary/try_non_result.reml`では、`type.propagate.operand_invalid`がprimary codeになり、MIR成果物を公開しません。対になる`try_inferred_result.reml`は、明示的な戻り値注釈がなくてもbody推論後に`Result`境界が確定し、公開可能になります。この対比で観測しているのは、「`?`をparseできるか」ではなく、「安全な境界を型検査で確定できるか」です。

### schema failure――producer成功後にconsumerが拒否する

future schema 0.3のX0003は、frontend sourceのparse/typecheck失敗ではありません。consumer入口が`frontend-mir/0.2`との不一致を検出し、backendはexit 2で終了してLLVM IRを作りません。

```mermaid
flowchart TD
    S["source"] --> P["lexer / parser"]
    P -->|syntax diagnostic| PF["parse owner: no frontend MIR"]
    P -->|AST| T["typecheck"]
    T -->|type diagnostic| TF["type owner: no frontend MIR"]
    T -->|publishable report| M["frontend MIR"]
    M --> C{"consumer input Gate"}
    C -->|current schema + known operation| OK["payload processing"]
    C -->|unsupported schema| SF["contract owner: no consumer artifact"]
    C -->|unknown / unsupported operation| OF["route owner: reject prelink"]
```

### operation failure――schema内の正準IDを理解できない

巻頭同期追補の残りを、ここへ統合します。schemaがcurrentでも、consumerはoperation pathと`StdApiId`を正準manifest上で照合します。一致しなければ`execution.mir.operation_unresolved`として拒否します。正準operationとして妥当でも、MIR engineが未実装なら`execution.mir.operation_unsupported`です。

たとえば`std.tools.lsp.server`は、未知名を似た既知routeへ丸めません。interpreterの検証testはoperation path、`StdApiId`、engine `mir`を診断detailsへ残します。さらにstage `prelink`とexpected ownerを確認し、codeが`execution.mir.operation_unsupported`になることを固定します。

この区別により、次の二つを混同しません。

- operation identityが壊れていて解決できません。
- identityは正しいものの、選択したengineでは利用できません。

12 route coverageも、frontend受理を全engineの実装済み状態へ丸めず、layer別availabilityを保持します。source表記からshared MIRへ正準identityを保つことと、各consumerで実行可能であることは別のGateです。

### failure matrixから調査入口を選ぶ

| failure | 代表code | 生成物 | 最初に開くowner |
| --- | --- | --- | --- |
| parse | `parser.syntax.expected_tokens` | frontend MIRなし | lexer/parser/recovery |
| type | `E7006` | frontend MIRなし | typecheck rule/environment |
| schema | `backend.mir.schema_version.unsupported` | consumer artifactなし | contracts/backend input |
| operation unresolved | `execution.mir.operation_unresolved` | 実行前に拒否 | canonical manifest/lowering |
| operation unsupported | `execution.mir.operation_unsupported` | 実行前に拒否 | route coverage/engine owner |

**publishability**は、内部で値を作れたかではなく、定めたdiagnostic・compatibility・route Gateを通って後段へ成功成果物として渡してよいかどうかという性質です。frontend、backend、interpreterはそれぞれ異なる公開境界を持ちます。

変更時には、表示、終了コード、成果物に加え、診断のownerとstageを確認します。これにより、「失敗した」という一語から、直すべき契約と再実行するtestを選べる状態へ進めます。

## 14. testを「保証」と「空白」に分けて読む

<!-- walkthrough -->

sourceを追うだけでは、理解した経路が実際に保護されているか分かりません。testは、実装者が固定したい入力と観測結果を示します。ただし、test名や成功件数だけを見ても保証範囲は読めません。各testを次の四点へ分解します。

1. setupはどの入口を呼んでいますか。
2. oracleは何を成功・失敗の基準にしていますか。
3. assertionはどのfieldや副作用を観測していますか。
4. その入口を通らない層や、assertしていない性質は何ですか。

ここでいう**oracle**は、期待結果と実測結果を比較して合否を決める基準です。広いsuiteがgreenでも、個別の主張に対応するoracleがなければ、その主張が直接保証されたとはいえません。

### 型推論testは関係をどこまで固定するか

`compiler/frontend/tests/typeck_inference_report.rs`は、小さなsourceを`ParserDriver::parse`へ渡します。diagnosticが空でASTがあることを確認してから、`TypecheckDriver::infer_module`を呼びます。

`typecheck_report_emits_typed_function_summary`が確認するのは、function名やparameter数だけではありません。二つのparameterが同じ未解決型変数を共有すること、戻り型label、scheme、dictionary referenceもassertします。したがって、Typed ASTがfunction summaryとparameter間の型関係を保持する証拠になります。

同じfileのconstraint testは、`fn double(x_int) = x_int + x_int`から`Constraint::Equal`が少なくとも一つ出ることを確認します。constraintの順序や総数は固定しないため、solver内部の並べ替えに過度に依存しません。一方で、どの`Equal`がどの型を結ぶかまではassertしていません。このtestだけからbinary inferenceの全規則を保証済みとは判断できません。

serialization testは`TypecheckReport`をJSONへ変換し、`typed_module`がobjectであり、`constraints`が空でないarrayであることを確認します。これはreportが観測可能な構造を持つ証拠です。CLI成果物の全fieldや順序を固定するsnapshotではありません。V01の固定traceにある`typed.json`は、CLI境界を通った具体例としてこの空白を補います。

### 診断testとCLI traceは異なる境界を見る

対象は次のtestです。

- `compiler/frontend/tests/typeck_error.rs::condition_violation_is_reported_as_json`

このtestは`if 42 then 1 else 0`からcode `E7006`が出ることを確認します。messageに`Bool`が含まれることもoracleです。serialization後にもcodeが残ることを確認します。

V01で用いた`compiler/frontend/tests/cli_examples/type_error.reml`は、function parameterをconditionにします。同じ言語規則を扱いますが、こちらはCLIのexit codeとMIR fileの不在まで観測します。unit testは型規則と診断構造を狭く固定し、CLI traceは引数処理、診断集約、公開Gate、file出力を含む縦断境界を固定します。

次のように、主張と必要な証拠を一対一で対応させると過大解釈を避けられます。

| 主張 | 主なoracle | それだけでは未保証なもの |
| --- | --- | --- |
| 型不一致を検出する | diagnostic codeと型名 | CLI exit、成果物非公開 |
| reportをJSON化できる | serde後のfield形 | 全fieldの長期互換性 |
| error時にMIRを出さない | exitと指定pathの不在 | backend側の拒否動作 |
| current MIRをbackendが受理する | consumer成功trace | future schemaの拒否 |

contractsのMIR testはcurrent、missing、old、future、malformed、foreign familyを分類します。また、header、wire、native、effect、patternのserde round-tripを確認します。X0002とX0003は、その契約をfrontend/backend binary間へ広げます。parserだけを直接呼ぶunit testには、CLI option、file I/O、artifact emit、process exitは含まれません。

### feature oracleは「その機能を通った」と証明する

終了値が一致しただけでは、狙った機能を通ったとは限りません。たとえばtrait methodを検証するprogramが、偶然同じ定数を別経路から返せば、終了値だけのassertionは退行を見逃します。**feature oracle**は、観測値が対象機能の働きに依存するように設計したoracleです。

V04の公開fixtureでは、qualified dispatch、複数target、制約付きfunctionのreturn・closure・recursionを別々に通し、MIR interpreterの終了値42を確認します。これにより、次の証拠を分離できます。

- trait/implをparseできました。
- caller obligationを解決できました。
- 隠しdictionary parameterをTyped ASTとMIRへ渡せました。
- interpreterが選んだmethodを実行しました。

ただし、MIR interpreterの成功をAOT、JIT、Wasmへコピーしてはいけません。engine選択後には別のtoolchainと実装経路があります。AOTやJITがunavailableなら、featureの意味失敗とは分けます。`execution.aot.toolchain_unavailable`と`execution.jit.orc_unavailable`は、各engineをこの構成で利用できないという境界証拠です。

### green suiteから非保証範囲を引き算する

広いfrontend suiteは退行検査として重要です。しかし、成功件数は本文のすべての説明を自動的に証明するわけではありません。主張ごとに、source、test、traceのどれが直接支えているかを記録します。

V01の最小例は、effect、trait dictionary、async、unsafe、native operandをすべて通るわけではありません。token成果物を求めた場合の二重lexingについて、性能測定もしていません。MIR expression IDの長期安定性や、module binding初期化のruntime順序も、この分冊のMIR形だけでは保証できません。

testを読む目的は、安心材料を数えることではありません。保証された境界と、次に証拠を追加すべき空白を同時に見つけることです。次節では、その読み方を実際の変更手順へ変換します。

## 15. source変更を入口からconsumerまで追跡する

<!-- walkthrough -->

コンパイラを理解する目的は、ファイルを暗記することではなく、変更がどの契約を横断するか予測できるようになることです。変更前に「新しい入力」「保持する情報」「公開する表現」「拒否する旧consumer」「固定するtest」を書き出すと、局所修正で終えてよいか判断しやすくなります。

ここでは三つの変更シナリオを、探索、実装、検証の順で追います。

### 新しいliteral表現を追加する

例として、新しい文字列delimiterを追加します。最初に、sourceからMIRまで保持すべき情報を決めます。単に通常文字列へ正規化してよいのか、delimiter種別をformatやdiagnosticのために残すのかで、変更範囲が変わります。

探索は次の順で行います。

1. lexerの`RawToken`とscannerで、開始条件と消費byte数を探します。
2. public `TokenKind`と`LiteralMetadata`で、後段へ渡す情報を確認します。
3. parserがliteral valueへ変換する箇所とASTの`LiteralKind`を追います。
4. typecheckが`Str`を付け、Typed ASTが必要なkindを保持するか確認します。
5. MIR projection、contracts wire、interpreter/backendのconsumerを確認します。

lexerではabsolute spanとprogress invariantを壊さないことが最優先です。normal、unterminated、empty、Unicode境界をtestします。scannerがerrorを返す場合も、同じsuffixを永久に読み直さないことを確かめます。

lexer testだけで変更を閉じると、tokenは出てもMIR projectionでdelimiter情報が失われる退行を見逃します。縦断fixtureでtokens、Typed AST、MIRを比較し、各層が保持すべきfieldを狭くassertします。巨大snapshotだけに依存すると、無関係な並び替えで差分が埋もれるため、意味上重要なfieldのassertionを併用します。

consumerが新kindを理解できない場合は、既存kindへ推測変換するのではなく、schema versionまたは明示的な診断で拒否します。追加した表現がwireの意味を変えるなら、frontendだけを更新して完了とはしません。

### `Span`の表現を変える

`Span`の変更は小さな型変更に見えて、source座標を使う全層へ波及します。たとえば`u32`から別型へ変える、line/columnをfieldに加える、endをinclusiveへ変える場合を考えます。

まず現在の不変条件を文章にします。V01の基準はabsolute byte座標とhalf-open rangeです。この基準から、次のconsumerを検索します。

- lexerのoffset加算とsource slice
- parserのchumsky range変換
- diagnostic formatterとsnippet抽出
- LSPのUTF-16 position変換
- Typed AST/MIR serialization
- debug informationとbackend metadata

endの意味をinclusiveへ変えるなら、型だけでなくlength、slice、containment、empty spanの式を同時に更新します。境界testはASCIIだけでなく、複数byteのUnicode文字と改行を含めます。

line/column cacheを`Span`へ直接加える案には、source file identityとencodingの問題があります。同じbyte rangeでも別fileでは意味が異なります。LSP columnはclientとの合意によりUTF-16単位になる場合があります。したがって、byte座標の正本と表示用projectionを分ける設計も比較します。

この変更の受理条件は「compileが通ること」ではありません。同じsource位置がlexer、diagnostic、LSP、MIR debug metadataで一貫して指され、別fileやUnicode境界で混線しないことです。

### shared MIR schemaへfieldを追加する

frontendの`MirModule`へfieldを追加し、JSONが出れば完了という変更ではありません。shared MIRではproducerとconsumerが別crate・別processになり得ます。

変更前に、fieldを三種類に分類します。

| 種類 | 例 | compatibility判断 |
| --- | --- | --- |
| 意味に必須 | 新しい実行variantの判別子 | 理解しないconsumerを拒否します |
| 意味に任意 | optimization hint | 無視した場合も同じ意味か検証します |
| 観測専用 | debug metadata | 欠落時の表示低下を許容するか決めます |

その後、contractsのheader/wire型、serdeのdefault/required方針、interpreter/backend decode、fixture、cache、execution transportを追います。optional fieldだからといって互換とは限りません。defaultで埋めるとconsumerが誤動作するfieldなら、schema Gateを上げてfail-closedにします。

versionを維持するか更新するかは、JSON構文としてdecode可能かではなく、旧consumerが意味を正しく扱えるかで決めます。versionを更新する場合はcurrent schemaの成功fixtureとfuture schemaの拒否fixtureをそろえます。producerとconsumerを同じ変更集合で再検証し、片側だけのgreen testで閉じません。

### 変更を閉じるための最小チェックリスト

三つの例に共通する確認項目は次のとおりです。

- 入力を最初に区別する層はどこですか。
- 後段へ保持する情報と、意図して捨てる情報は何ですか。
- 内部生成と外部公開を分けるGateはどこですか。
- 未対応consumerはどのcodeとownerで拒否しますか。
- unit test、契約test、縦断traceのどれで各主張を固定しますか。
- 今回保証しないengineや性能特性を明記しましたか。

変更範囲はファイル数ではなく、意味が渡る境界で決まります。この見方を使えば、検索結果の長い一覧から、同時に更新すべき契約だけを選べます。

## 16. 読解を確認する十の問い

ここまでの経路を、ファイル名の暗記ではなく「なぜそうなるか」で確認します。すぐ下の本文を探すだけでなく、repositoryを開いて根拠となるsymbolとtestを一つずつ指してください。

1. `--emit-tokens`を付けると、通常parse経路とは別にlexする可能性があるのはなぜでしょうか。
2. suffix lexerが返す相対rangeを、source全体のabsolute rangeへ変える計算はどこでしょうか。
3. parser recoveryでASTが得られても、MIRを成功成果物として出さないGateはどこでしょうか。
4. ASTのreturn annotationと、Typed ASTのexpression typeは何が違うでしょうか。
5. `TypedExpr`が`std_api_id`と`runtime_call_id`を持つのはなぜでしょうか。
6. `main`のbodyがMIRで`body: 5`を指すとき、ID 5からleafまで何をたどるでしょうか。
7. sourceに二つしかないmodule bindingから、隠しfunctionとinit functionが生まれるのはなぜでしょうか。
8. MIR JSONをdecodeできることと、schema compatibleであることはなぜ別でしょうか。
9. parse、type、schema、operationの失敗では、最初に拒否するownerと非公開になる成果物がどう違うでしょうか。
10. 新しいliteralを加えたとき、lexer以外のどの層とtestを再検証するでしょうか。

答えには、結論だけでなく境界を一つ添えます。たとえば問8なら「serdeでfieldを読めても、future schemaの意味をconsumerが理解できるとは限らないためです」と説明します。さらに`classify_mir_schema_version`とfuture schema拒否testを指せれば、概念と実装がつながります。

### repositoryを使う五つの練習

最初の練習では、`lex_source_with_options`で`offset += consumed`へ到達する分岐を探します。error recoveryを含め、入力を消費せず同じloopへ戻る経路がないか確認してください。見つけた不変条件を一文で書き、対応する境界testを挙げます。

二つ目は、`ParserDriver::parse_with_options`でlexer error、parser error、normalization diagnosticが合流する順序を図にします。診断が同じ配列へ入ることと、ownerが同じであることを混同しないようにします。

三つ目は、`TypecheckDriver::infer_module_from_ast`から`TypedModule`へfunctionが追加される箇所を探します。そこからMIR loweringへ渡る値を追い、型情報のうちwireへ残るものとfrontend内部だけのものを分けます。

四つ目は、`MirExprBuilder::lower_expr`の`Block`と`Binary`を使います。小さなsourceの式IDを手で予測し、emitされたMIRと比較してください。IDの具体値が長期APIなのか、その一回のbuild内で参照を結ぶ局所識別子なのかも区別します。

五つ目は、`classify_mir_schema_version`のmissing、malformed、foreign family、old、futureが返す分類をtestと照合します。各分類について、payload処理へ進むかどうか、診断codeとexitが何かを表にします。

### 理解できたと判断する基準

すべてのpathを暗記する必要はありません。次の三つができれば、V01の地図を再利用できます。

- 観測したartifactから、一つ前の内部表現と生成ownerへ戻れます。
- failure codeから、最初に調べるGateと非公開成果物を説明できます。
- 変更案から、unit test、契約test、縦断traceの必要な組合せを選べます。

答えに詰まった箇所は、この分冊の欠点ではなく、次の読解の入口です。pathを検索し、呼出元とtestを一つずつ足せば、地図を現在の実装へ更新できます。

## 17. sourceからshared MIRまでの地図を持ち出す

一つのReml sourceは、文字列のままbackendへ渡りません。lexerがabsolute byte span付きtokenへ分け、parserが診断と回復情報を伴うASTへ構造化します。typecheck driverはenvironment、constraint solver、意味validationを統括し、各式に型と解決IDを持つTyped ASTを作ります。MIR loweringは所有木をfunction-localな式IDの配列へ射影し、module bindingを隠しfunctionとinit functionへ変換します。最後にcontracts crateのschema、producer、target、wire型が、成果物をconsumerとの共有契約にします。

この経路から、三つの設計原則を持ち出せます。

第一に、段階を越えるときは情報をすべて複製するのではなく、後段の判断に必要なものを選んで保持します。spanやliteral kind、正準operation IDがその例です。情報が消えたときは、前段が生成したかだけでなく、境界のprojectionが運んだかを確認します。

第二に、candidateを内部生成できることと、成功成果物として公開できることは別です。parse/type diagnostic、`TypecheckReport::can_publish_mir`、schema compatibility、operation availabilityは異なるownerのGateです。表示filterで見えなくしたerrorも、意味上存在しなかったことにはなりません。

第三に、ASTの所有木、MIRのID配列、JSON transportは、同じprogramを別の目的で表します。一方の形をそのまま他方の設計基準にしません。木は構造を読みやすくし、ID配列は参照とserializationを安定して扱い、wire契約はprocess・crate境界で互換性を判定できるようにします。

### 次の分冊へ渡す問い

V02ではrepositoryとcrate境界を、抽象的な箱の一覧ではなく、この変換経路を支える依存関係として読みます。

- `reml_frontend`が`reml_contracts`へ依存するのは、どの共有型を必要とするためでしょうか。
- contractsがfrontendへ逆依存しないことで、どのconsumerが独立できるでしょうか。
- Cargo featureやbuild scriptは、どのengineとnative toolchainを選ぶでしょうか。
- binary境界を越えた失敗は、library errorとprocess exitへどう射影されるでしょうか。
- manifest、fixture、coverage台帳は、crate間の暗黙知をどう検査可能な契約へ変えるでしょうか。

V01で得たcall chainとfailure matrixを手元に置けば、crate図の矢印を実際の値と診断の流れとして読めます。次巻の目的は依存関係を列挙することではありません。変更がどのbuild境界とconsumerへ届くかを予測できる地図へ広げることです。

### Static Traits v1追補: packageから共有MIRまで

traitを含むpackage経路では、sourceだけでなくresolved lock、`reml.trait-environment/3`、`reml.trait-code/1`がfrontend入力になります。environmentはcoherence/proof/item contractを、code artifactはpackage namespace済み依存MIRを所有します。frontendは相互hashを検証してroot MIRへmergeし、依存impl本体を含む一つの共有MIRをbackendへ渡します。欠落、改竄、schema不一致がある場合は、部分MIRを公開しません。
