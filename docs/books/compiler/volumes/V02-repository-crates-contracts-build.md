---
title: "Reml コンパイラ・ソースコード完全解説 分冊2"
subtitle: "repository・crate・contracts・build境界"
volume: "V02"
baseline_edition: "SCC2-ED20-RPDEH"
revision_plan: "RCBR-20260827"
lang: "ja-JP"
---

# repository・crate・contracts・build境界

> **2026-09-21 current差分:** 旧 `reml.conductor-plan/1` は現行writer/実行契約ではない。共有正本は `reml.execution-graph/1` と `reml.execution-graph-abi/1` であり、旧wireは現行実行経路外の履歴として扱う。

> **2026年12月の変更。** `match` の正規表現パターンは、コンパイル時に照合表へ変換するようになり、PCRE2 と vcpkg は要らなくなりました。PCRE2 に触れる説明は、当時のソースの解説として残しています。現在の規則は [正規表現パターン](../../../../spec/values/patterns.md#正規表現パターン)、変換は [compiler/pattern-table](../../../../compiler/pattern-table/README.md) を参照してください。

この分冊では、V01で追った値がcrateとprocessの境界をどう越えるかを読み解きます。

## 1. 一つのprogramの背後にある複数の境界

<!-- walkthrough -->

V01では、一つのReml sourceがtoken、AST、Typed AST、shared MIRへ変わる道を追いました。V02では同じ道を、関数の内部ではなく境界から見直します。

中心となる問いは「ある値の型と意味を、別のcrateやprocessがなぜ理解できるのか」です。この問いを追うと、directoryの役割だけでなく、変更がどこまで波及するかも分かります。

### 一つの「接続」を四種類に分ける

大きなrepositoryを最初にdirectory treeだけで読むと、名前は覚えられても値と責任の向きが見えません。まずV01のshared MIRを手掛かりに、接続を次の四種類に分けます。

| 接続 | 何を渡すか | 主な検査者 |
| --- | --- | --- |
| Cargo dependency | Rustの型・関数 | rustcとCargo |
| serialized artifact | version付きMIRなど | producer/consumerのcompatibility Gate |
| native link | archive、dynamic library、symbol | build scriptとlinker |
| subprocess protocol | 引数、標準入出力、exit code、file | 呼出側とCLI |

どれも図では矢印ですが、壊れ方が異なります。Rust型の不一致はcompile時に見つかることがあります。JSONはdecodeできても意味がcompatibleとは限りません。native symbolの欠落はlink時またはload時まで現れない場合があります。subprocessではRustの型検査が境界を越えて働かないため、診断codeやschemaを明示的に固定する必要があります。

### 現行crate graphへV01の値を重ねる

現行manifestでは、frontendがcontracts、syntax、adapter、runtimeへ依存します。interpreterとLLVM backendはcontractsを共有します。executionはcontracts、frontend、syntax、interpreter、LLVM backendへ直接依存し、engine選択と実行調停を担います。

```mermaid
flowchart LR
    C["reml_contracts"] --> F["reml_frontend"]
    C --> I["reml_interpreter"]
    C --> B["reml-llvm-backend"]
    C --> E["reml_execution"]
    S["reml_syntax"] --> F
    S --> E
    A["reml_adapter"] --> F
    R["reml_runtime"] --> F
    F --> E
    I --> E
    B --> E
    F -->|"shared MIR"| I
    F -->|"shared MIR"| B
```

上側の矢印はCargo dependency、下側の`shared MIR`は値の論理的な受渡しです。同じ二つのcrateの間に複数種類の関係が存在する場合があります。

ここはbaselineからcurrent truthへ訂正した箇所です。旧稿はexecutionがfrontendへCargo依存せず、外部binaryやMIR fileだけで接続し得る構成として説明していました。現在の`compiler/execution/Cargo.toml`には`reml_frontend`と`reml_syntax`のlocal path dependencyがあります。したがって、executionのdependency closureにはfrontendが入ります。

一方、この訂正から「すべてのengineがfrontend内部型を直接実行する」と結論してはいけません。interpreterとbackendが理解する共有境界にはcontractsのwire型があり、MIR schemaとoperation Gateも残ります。Cargo graphと実行時の値の流れは重なりますが、同じ図ではありません。

### producer・consumer・orchestratorを区別する

V01の経路ではfrontendがMIR producerです。interpreterとLLVM backendはconsumerです。executionは利用するconsumerを選び、入力準備、能力判定、結果の統一表現を調停するorchestratorです。

役割を分ける理由は、失敗時のownerが異なるためです。

- producerが不正なwireを作れば、frontendまたはcontracts projectionを調べます。
- consumerがcurrent schemaを拒否すれば、consumer入口とcompatibility testを調べます。
- engineが利用不能なら、executionの選択、feature、toolchainを調べます。
- native symbolが欠ければ、runtime、build script、link directiveを調べます。

「コンパイルに失敗した」という一言では、どの境界を直すか決まりません。値、契約、build、実行方式のどこで最初に拒否されたかを確認します。

### この分冊でいうbuild

ここでのbuildは、Reml sourceをMIRへ変換するcompile passだけを指すのではありません。Rust packageをcompileし、必要ならC/C++ sourceをnative archiveへまとめ、さらにlibraryの探索位置とlink規則を伝えてbinaryやlibrary artifactを作る工程までを含みます。

V01はprogramの意味が各内部表現へどう移るかを扱いました。V02は、その変換器自体をどのfeature、target、platform、toolchain構成で存在させるかを扱います。

読了後には、次の四つの変更を区別できることを目指します。

1. 既存crateへRust moduleを追加します。
2. crate間にCargo dependencyを追加します。
3. Cargo featureでcompile対象を変えます。
4. build scriptとlinkerでnative objectを成果物へ含めます。

同じ一行の変更でも、再検証するclosureと失敗時点は異なります。次節では、その違いを読み違えないために、Git repository rootとCargo workspace rootを分けます。

## 2. Git repositoryとCargo workspaceを分ける

<!-- walkthrough -->

Remlは仕様、compiler、tooling、example、reportを一つのversion control repositoryに置いています。この構成は**monorepo**です。しかし、monorepoであることと、Cargo workspaceが一つであることは同じではありません。

この節の問いは「いま実行するCargo commandが、どのpackageとdependency closureを対象にするか」です。filesystemの親子関係ではなく、Cargoが認識するmanifestを基準に答えます。

### リポジトリ直下のワークスペース

ルートの `Cargo.toml` に常設するワークスペースは、構文、共有契約、シナリオ試験の 3 パッケージで構成します。主な設定を抜粋します。

```toml
[workspace]
members = ["compiler/contracts", "compiler/syntax", "tests/reml_e2e"]
default-members = ["compiler/contracts", "compiler/syntax"]
resolver = "2"
```

`cargo test --locked` は既定の 2 パッケージを検査します。LLVM や実機は不要です。シナリオ試験は実行時に引数が必要です。全メンバーのコンパイルだけを確認するには `cargo test --locked --workspace --no-run` を使います。

個別の契約試験には次のどちらも使えます。

```console
cargo test --locked -p reml_contracts
cargo test --locked --manifest-path compiler/contracts/Cargo.toml
```

### 四つのrootを言い分ける

| 呼び方 | このrepositoryで指すもの |
| --- | --- |
| repository root | Git管理全体の入口 |
| compiler directory | 複数のパッケージを置くソース上の親ディレクトリ |
| package root | 個々の`Cargo.toml`があるdirectory |
| workspace root | Cargo metadataがそのinvocationで返すroot |

contracts のマニフェストを指定して `cargo metadata --no-deps` を実行すると、`workspace_root` はリポジトリ直下です。構文と契約のパッケージは同じロックファイルと出力先を使います。frontend や execution はルートの `exclude` に含まれ、個別のパッケージディレクトリがそれぞれのワークスペースの起点になります。

```mermaid
flowchart TD
    Repo["Git repository root"] --> WS["Cargo.toml"]
    WS --> Contracts["compiler/contracts"]
    WS --> Syntax["compiler/syntax"]
    WS --> E2E["tests/reml_e2e"]
    Repo --> Frontend["compiler/frontend"]
    Repo --> Execution["compiler/execution"]
```

この図では、ルートの Cargo.toml から線が出ている 3 つがワークスペースのメンバーです。

### manifest入口はdependency closureと副作用を選ぶ

**dependency closure**は、あるpackageをbuildするためにCargoが再帰的に必要とするdependencyの集合です。入口manifestが違えば、compile対象とbuild scriptの副作用も変わります。

contractsのtestは、frontendやruntimeをclosureへ含めずに実行できます。syntaxも小さな依存集合で検証できます。一方、frontendはruntimeへのproduction dependencyを持つため、frontend buildはruntimeのbuild scriptとnative projectの影響を受けます。

現行executionはcontracts、frontend、syntax、interpreter、LLVM backendへのlocal path dependencyを持ちます。旧稿にあった「executionのclosureにfrontendは入らない」という説明は、現在は当てはまりません。入口を選ぶときはdirectory名から推測せず、対象時点の`cargo metadata`で確認します。

### 独立manifestの利点と負担

独立manifestなら、contractsだけのtestでruntime native buildを必ず巻き込む必要はありません。関心のあるclosureを小さく選べます。

一方で、packageごとにtarget directoryやlockfileが分かれる場合があります。同じthird-party crateのversionやfeatureを一括監査しにくく、crate横断変更では複数の`cargo test --manifest-path`を明示的に実行する必要があります。

今後さらにメンバーを増やす場合も、build output共有による速さだけで判断できません。feature unification、lockfile、build script output、root運用との衝突を評価します。

所属するワークスペースが違うクレート同士でも、依存関係があります。path dependency、wire schema、native ABI、CLI protocolが境界を越えて各crateを結びます。一つのRust type systemで全体を同時compileしない境界があるからこそ、version、validation、diagnosticを明示したcontractが必要です。

次節では、一つのmanifestの中でも混同しやすいpackage、crate、target、artifactを分けます。

## 3. package・crate・target・artifactを別のものとして読む

<!-- walkthrough -->

一つの`Cargo.toml`を見ても、そこから一つの実行ファイルだけが生まれるとは限りません。この節では、似た四語を「宣言」「コンパイル単位」「生成対象」「生成結果」の順で分けます。

| 用語 | 答える問い |
| --- | --- |
| package | どの`Cargo.toml`が名前、version、dependencyを宣言しますか |
| crate | rustcが一回のcompilation unitとして何を扱いますか |
| target | Cargoがどのlibrary、binary、test、example等を生成対象にしますか |
| artifact | compile/link後にfilesystemへ何が現れますか |

### 一つのpackageが複数crateを持つ

frontend manifestは、libraryと二つのbinaryを明示しています。

```toml
[package]
name = "reml_frontend"

[lib]
name = "reml_frontend"
path = "src/lib.rs"
doctest = false

[[bin]]
name = "reml_frontend"
path = "src/bin/reml_frontend.rs"

[[bin]]
name = "remlc"
path = "src/bin/remlc.rs"
```

package名とlibrary crate名は同じ`reml_frontend`ですが、同名のbinary crateと`remlc` binaryもあります。V01で読んだ`src/bin/reml_frontend.rs`は、package全体そのものではなく、一つのbinary入口です。

さらに`tests/*.rs`はintegration test targetとして自動検出されます。現行の`cargo metadata --no-deps`では、library、二つのbinary、多数のintegration testが同じpackageの`targets`配列に並びます。manifestに明示された節だけを数えてpackageの全入口を決めてはいけません。

### package名・dependency key・crate pathを分ける

Rust identifierはhyphenを含められませんが、Cargo package名にはhyphenを使えます。LLVM backendのpackage名は`reml-llvm-backend`です。consumerはdependencyを次のように宣言します。

```toml
reml_llvm_backend = {
  package = "reml-llvm-backend",
  path = "../backend/llvm"
}
```

ここには三つの名前があります。

1. `reml_llvm_backend`はconsumer側のdependency keyであり、Rust sourceのcrate pathになります。
2. `reml-llvm-backend`は参照先manifestのpackage名です。
3. `../backend/llvm`はmanifestを取得するfilesystem位置です。

renameやpackage splitでは、どの名前を変えるかによって影響が違います。sourceの`use`だけを検索するのではなく、consumer manifestと参照先manifestも確認します。

### `publish`とRust APIの公開は別軸である

frontendやcontractsの`publish = false`は、通常のcrates.io公開を行わない意図をCargo metadataへ示します。これは`pub struct`がないという意味ではありません。contractsのpublic型はrepository内の複数consumerが利用します。

反対に、manifestにlicenseやdescriptionがあっても、固定commitの配布手順やsemver保証まで自動的に成立するわけではありません。Cargo metadata上の配布方針と、Rust itemの可視性と、projectが約束する互換性を分けます。

### crate typeは同じsourceのlink契約を変える

runtime library targetは三つのcrate typeを指定します。

```toml
[lib]
path = "src/lib.rs"
crate-type = ["rlib", "cdylib", "staticlib"]
```

- `rlib`はRust consumerが使うlibrary artifactです。
- `cdylib`はdynamic loaderや他言語境界で使うdynamic libraryです。
- `staticlib`はRust codeとdependencyをstatic libraryへまとめます。

同じ`src/lib.rs`から作っても、consumerとlink方法は異なります。frontendがRust dependencyとしてruntimeを使う経路と、executionや外部toolがdynamic runtimeを探す経路を同一視しません。

### 自動検出とrequired featureを確認する

Cargoは規約により、manifestへ列挙していないtargetも自動検出できます。対象は`src/main.rs`、`src/bin/*.rs`、`tests/*.rs`、`examples/*.rs`、`benches/*.rs`です。

現行execution metadataにはlibraryと複数のbinary/test targetが現れます。代表例は`reml`、`reml_execution_aot`、`reml_jit_bench`、`reml_mir_dap`、`reml_orc_executor`、`reml_promotion_verify`です。

targetがmetadataに存在しても、default invocationで必ずcompile/runされるとは限りません。runtimeの`plugin_wasm_bridge` testは`wasm_plugin_host`、numeric benchmarkは`numeric`を`required-features`として要求します。Cargoはtargetを認識した後、選択されたfeatureが要求を満たすか検査します。

```text
manifest/source tree
        ↓ target discovery
cargo metadata上のtarget
        ↓ feature・platform・profile選択
compile対象
        ↓ compile/link成功
artifact
        ↓ load・実行前提
runtime availability
```

この段階を分けると、次の過大解釈を防げます。

- metadata成功はRust/C++ compile成功を保証しません。
- compile成功はlinkまたはdynamic load成功を保証しません。
- artifactが存在しても、選択engineの機能が利用可能とは限りません。

manifestはbuild graphの宣言であり、build resultではありません。次節では11 packageのlocal dependencyを抜き出し、どの変更がどのconsumerへ届くかを読みます。

## 4. 11 packageの依存グラフを変更の波及図として読む

<!-- walkthrough -->

`compiler/`配下には現行11個の`Cargo.toml`があります。すべてを同じ深さで読む前に、local path dependencyだけを抜き出します。最初の目的は、各packageの実装詳細ではなく「この契約を変えたら、どのconsumerを再検証するか」を知ることです。

### current graphをmetadataから作る

現行のnormal dependencyを簡略化すると次の形です。

```mermaid
flowchart LR
    Contracts["contracts"] --> Runtime["runtime"]
    Contracts --> Rffi["runtime/ffi"]
    Contracts --> Frontend["frontend"]
    Contracts --> Interpreter["interpreter"]
    Contracts --> Backend["LLVM backend"]
    Contracts --> Execution["execution"]
    Syntax["syntax"] --> Frontend
    Syntax --> Execution
    Adapter["adapter"] --> Frontend
    Adapter --> Rffi
    Runtime --> Frontend
    Frontend --> Execution
    Interpreter --> Execution
    Backend --> Execution
    Rffi -. "frontend dev-dependency" .-> Frontend
    Bindgen["ffi_bindgen"]
    Xtask["xtask"]
```

矢印はdependencyからconsumerへ向けています。たとえば`contracts --> frontend`は、frontend manifestがcontractsへ依存するという意味です。

この図もbaselineから訂正しています。旧図にはexecutionからfrontend/syntaxへの直接関係がありませんでした。現行execution metadataは両方をnormal local dependencyとして持ちます。したがって、frontendのpublic Rust API変更はexecutionのcompileへ直接波及し得ます。

### contractsは依存反転の支点である

contractsはRemlの他のlocal packageへ依存せず、serde系の外部dependencyを使います。一方、frontend、interpreter、backend、execution、runtime、runtime/ffiがcontractsを参照します。

共有型をcontractsへ置くと、consumerはproducer実装ではなく契約へ依存できます。もしcontractsがfrontendのprivate ASTをimportすれば、interpreterがMIR wireを使うだけでもfrontend実装をclosureへ取り込み、循環の原因になります。

ただし、中央にあるからといって何でも置いてよいわけではありません。複数consumerがversion付きで共有すべき型、診断、列挙値だけを置きます。frontend専用helperまで移すと、変更頻度の高い実装詳細が全consumerのrebuildと互換判断へ波及します。

### 小さなcrateの名前から責務を推測しない

syntaxはserdeへ依存する小さなcrateで、frontendとexecutionが利用します。名前だけを見ると「parserと主要ASTを所有する層」と想像できますが、現行の主要parser/ASTはfrontend側です。syntaxは軽量なsource indexやDTO境界を担います。

adapterはhost capabilityやplatform情報をfrontendとruntime/ffiへ提供します。runtime本体はadapterへ直接依存しません。frontendはadapter、contracts、runtime、syntaxをnormal dependencyとして持ちます。

この形は、理想化した「frontendはruntimeを一切知らない」という層図とは異なります。現在のsourceが必要とする標準surfaceやruntime型を正本とし、望ましい将来図を現行の説明へ混ぜません。

### executionは複数の意味境界を束ねる

interpreterはcontractsを通してshared MIRを読みます。LLVM backendもcontractsをlocal dependencyに持ちます。executionは両consumerに加え、contracts、frontend、syntaxへ依存します。

ここで二つの波及を分けます。

- frontend public Rust APIの変更は、Cargo dependencyを通じてexecution compileへ届きます。
- shared MIR schemaの変更は、contractsを通じてinterpreter/backendの互換判定へ届きます。

同じ変更が両方へ関係することもあります。frontend内部のMIR型を変えただけでwire projectionが同じなら、consumer schemaは変わらない場合があります。反対にwireの意味を変えた場合は、Rust compileが通ってもconsumer traceを再検証します。

### normal・dev・link dependencyを分ける

runtime/ffiはadapterとcontractsへnormal dependencyを持ちます。frontendからruntime/ffiへの線はdev-dependencyです。frontend libraryを利用する全consumerへ常に伝播するnormal edgeではなく、frontend自身のtest、example、benchmark等で使う境界です。

またruntime/ffiは、featureとbuild scriptを通してnative archiveをlinkする場合があります。この接続はCargo path dependencyだけでは表せません。build scriptがarchiveの存在、変更監視、linker directiveを管理します。

図でnormal、dev、native linkを同じ実線にすると、production closureやcycleを読み違えます。変更時にはedgeの種類まで確認します。

### DAGをtest選択へ変える

Cargoのnormal dependency graphは、向きがあり循環しないDAGです。しかし、実行時のsubprocessやartifact feedbackまでCargo edgeとして表すわけではありません。Cargo DAGはcompile closureの地図であり、system全体のsequence diagramではありません。

変更元ごとの最初の検証範囲は次のように選べます。

| 変更元 | 最初に再検証する範囲 |
| --- | --- |
| contracts wire型 | contracts、frontend projection、interpreter、backend、execution trace |
| syntax DTO | syntax、frontend adapter、execution consumer |
| frontend public API | frontend、execution compile/test |
| runtime public API/build | runtime、frontend、関連native link |
| interpreter/backend API | 対象consumerとexecution orchestration |
| runtime/ffi dev surface | runtime/ffiとfrontend test closure |

ffi_bindgenとxtaskは現行ではlocalのReml dependencyを持ちません。これは機能が重要でないという意味ではありません。compiler coreをclosureへ入れずにtoolをbuildできる一方、生成fileやcommand protocolの一致は専用testで固定する必要があります。

依存グラフを読んだ後は、契約の下流からconsumerへ進みます。次章ではcontracts crateを「共有物の置き場所」ではなく、依存方向と互換判定を安定させる支点として詳しく読みます。

## 5. contracts crateは共有物置ではなく依存反転の支点である

<!-- walkthrough -->

前章では、複数のcrateから`reml_contracts`へ向かう依存辺を確認しました。ここでの問いは「なぜ共有型を各実装crateへ置かないのか」です。答えを先に言えば、producerとconsumerの双方が、特定の実装から独立した同じ意味・形式・拒否条件を参照できるようにするためです。

`compiler/contracts/Cargo.toml`にはRemlのlocal dependencyがありません。通常依存は`serde`と`serde_json`だけです。この小さな依存closureに、境界を越えて運ぶ所有値、schema version、検証関数を置きます。frontendのAST、LLVMのcontext、runtimeのraw pointerなど、特定実装の内部型は置きません。

### 25 moduleを役割群として読む

現行のcrate rootには25 moduleがあります。名前を順に暗記するより、責任で分けると見通しがよくなります。

| 役割群 | 主なmodule | 境界で固定するもの |
| --- | --- | --- |
| build・CLI・実行 | `build`、`cli`、`cli_surface`、`execution`、`target_profile` | request、結果、終了、target、engine能力 |
| 中間表現・公開記述 | `mir`、`dsl_export`、`embedding_map`、`native_embedding` | transport形式、sourceとの対応、effect |
| 標準API | `stdlib_api`、`stdlib_surface`、`stdlib_typed_contract`、`stdlib_route_coverage`、`std_math` | 正準名、型、実装route、証拠 |
| Wasm・WASI | `wasm_artifact`、`wasm_component`、`wasi_capability`、`wasi_async` | artifact表面、WIT mapping、capability、非同期状態 |
| 測定・昇格 | `measurement`、`promotion` | 同一identityの測定、証拠付き昇格判断 |
| 横断route行列 | `reml_execution_routes::async_execution_routes`、`reml_execution_routes::public_execution_routes`、`reml_execution_routes::execution_availability`、`reml_execution_routes::parse_execution_routes` | operationごとのengine・target・証拠の対応 |
| 識別子 | `api_id` | domain分離されたstable ID |

この分類はRust上のsubpackageを意味しません。読み始める順序を示す案内です。特にroute行列は実装そのものではなく、checked-inしたCSVやJSONを読み、正準manifestや証拠pathとのずれを検査するprojectionです。「契約に載った」ことと「すべてのengineで実行できる」ことを同一視しないために存在します。

### 依存の向きと値の流れを分ける

**依存反転（dependency inversion）**とは、高水準の方針と低水準の実装が互いの具象型へ直接結合せず、双方が抽象的な境界へ依存する設計です。ここではfrontend、backend、interpreter、execution、runtimeなどがcontracts型をimportし、contractsはそれらの実装型を知りません。

```mermaid
flowchart TD
    Frontend["frontend producer"] --> Contract["reml_contracts\nowned DTO + version + validation"]
    Interpreter["MIR interpreter"] --> Contract
    Backend["LLVM backend"] --> Contract
    Execution["execution orchestration"] --> Contract
    Runtime["runtime / FFI"] --> Contract
    Contract -. "依存しない" .-> Impl["AST / LLVM context / runtime pointer"]
```

この矢印はCargoの依存方向を示しており、consumerからdependencyへ向いています。一方、実行時の値はfrontendからMIR consumerへ流れます。同じ2つのcomponent間でも、source dependencyとdata flowは逆向きになり得ます。図を読むときは、矢印が「import」と「値の提供」のどちらを示すかを最初に確かめます。

### DTOはlogicのない袋ではない

**DTO（data transfer object）**は、component境界を越えて値を運ぶデータ構造です。contractsのDTOは原則として`String`、`Vec`、`BTreeMap`、数値、enumなどを所有します。producerのlifetimeから独立してserializeでき、別processやchecked-in artifactへ渡せます。

ただし、DTOだからmethodを持てないわけではありません。`validate`は、その値だけで判定できる局所的不変条件を検査します。たとえば`BuildArtifactRequest::validate`はtargetとartifact kindの組合せを閉じますが、compiler commandは起動しません。frontendのsymbol tableを引く、LLVM moduleを作る、raw pointerを呼ぶ、といったconsumer固有の処理は境界の外です。native operandやownership modeをenumで表すことと、それをunsafeなmachine operationへ変換することも分離されています。

### crate versionとcontract versionは別物である

`reml_contracts`のpackage versionは`0.1.0`ですが、個々のtransportには独立したversionがあります。たとえばMIR schemaは`frontend-mir/0.2`、MIR target contractは`0.2`、execution contractは`reml-execution/0.1`です。一つのcrate releaseが複数のprotocolを運ぶため、package semverだけでartifact compatibilityを判断してはいけません。consumerは、自分が読むschema family、version field、ABI versionを確認します。

この分離には費用もあります。共有crateへ型を集めすぎれば、無関係なconsumerまでrebuildされ、概念のownerが曖昧になります。反対に各crateが同じenumや文字列を独自定義すれば、variant、serialization tag、拒否条件がずれます。境界へ置く候補は「独立した複数consumerが同じ意味を共有するか」「version付きtransportや局所validationが必要か」で選びます。parser ASTやLLVM builderのような実装詳細は置きません。

変更時にはRustのcompile成功だけを互換性の証拠にしません。serde defaultで古いJSONをdecodeできても、そのdefaultが意味上安全とは限りません。enum variantの追加は外部consumerのdecodeやmatchへ影響します。version定数の更新はfixture、cache、CLI、backend preflightへ波及します。依存反転は影響を消す仕組みではなく、影響を追跡できる一つの境界へ集める仕組みです。

この章の要点は、contractsを「多くのstructが置かれたcrate」ではなく、実装間で同一視してよいものと、同一視してはいけないものを固定する支点として読むことです。次章では、その意図を`validate`とnegative testから具体的にたどります。

<a id="contracts-build-request"></a>
<a id="contracts-vocabulary"></a>

## 6. contractsの語彙をvalidationの形から読む

25 moduleをAPI一覧として暗記する必要はありません。まず「似ているが同一ではない概念を、どの条件で拒否するか」を探します。buildとexecution、文字列pathとstable ID、management commandの終了とprogramの終了、Cargo featureとprogram requirementが代表例です。

### build requestは実行requestではない

<!-- walkthrough -->

`compiler/contracts/src/build.rs`はCargoが実行するbuild scriptではありません。`reml_contracts::build`というRust moduleで、programを実行せずartifactを構築するための共有契約を定義します。package rootの`build.rs`とは、同名でも責任と副作用が異なります。

`BuildArtifactRequest::validate`の中心は、`CanonicalTarget`と`BuildArtifactKind`の閉じた組合せです。

```rust
let compatible = matches!(
    (&self.target, self.artifact_kind),
    (CanonicalTarget::Native, BuildArtifactKind::NativeExecutable)
        | (CanonicalTarget::Wasm32UnknownUnknown, BuildArtifactKind::CoreWasmModule)
        | (CanonicalTarget::Wasm32Wasip2, BuildArtifactKind::WitLibraryComponent)
        | (CanonicalTarget::Wasm32Wasip2, BuildArtifactKind::WasiCommandComponent)
);
```

native targetからWASI commandを作る、といった曖昧なfallbackは許しません。`wasm_artifact_matrix_is_closed`は、成功する組合せと失敗する組合せを固定するtestです。`native_build_is_not_an_execution_request`は、native executableの構築要求に実行engineやprogram argumentが混入しないことを確認します。

`RunArtifactMetadata`も名前に`Run`を含みますが、行うのはschema、identity、digest、project metadata、target/artifact整合の検査だけです。`run_artifact_metadata_uses_the_spec_name_and_validates_digests`はdigestの形式不正を拒否します。`validate`は入力を読み`Result`を返す局所検査であり、filesystemやsubprocessを操作するbuild scriptではありません。

### stable IDはdomainを境界で固定する

`api_id.rs`の`StdApiId`、`EffectOpId`、`RuntimeCallId`は、いずれもtransparentな`u64` newtypeです。内部ではdomain bytesとkey bytesをFNV規則でhashします。同じ文字列keyでもdomainが異なれば別IDになります。

ここでいう**stable**は暗号学的安全性でもcollision不可能性でもありません。正準keyからreleaseをまたいで決定的なIDを得る規則です。newtypeにすることで、関数signature上も標準API、effect operation、runtime callの取り違えを減らせます。testは同一入力の決定性とdomain separationを確認します。

V01でTyped ASTが`std_api_id`や`runtime_call_id`を運んだ理由もここへつながります。frontendが正準IDを付け、MIRが運び、backendとinterpreterが同じdomainでrouteを引きます。各層が文字列aliasを独自解決するのではなく、正準化の規則を共有します。

### CLI contractは二種類の終了を分ける

`cli.rs`はoutput format、color、summary、build profile、canonical target、exit class、diagnostic envelopeなどを定義します。重要なのは、CLI自身のusage/config/temporary failureと、起動したprogramのexit statusを一つの整数の意味へ潰さないことです。testもmanagement exitとprogram exitがdistinctであることを検査します。

`cli_surface.rs`はcommandごとにstage、owner、output policy、exit policyを記述します。これはhelp textの見栄えだけの表ではありません。frontend owner、execution owner、planned commandをmachine-readableに区別し、completion、inspection、testが同じsurfaceを参照できるようにします。`invalid_surface_fails_closed`は重複や矛盾したdescriptorを拒否します。

したがって「helpに表示された」は「実装ownerがあり、実行まで成功する」の証明ではありません。surface manifestは公開入口の契約であり、owner側のintegration testが次の証拠です。

<a id="contracts-execution"></a>

### execution contractは三つのfeature層を混同しない

<!-- walkthrough -->

`execution.rs`を読む前に、次の三つを分けます。

| 層 | 例 | 問い |
| --- | --- | --- |
| Cargo feature | `reml_execution/orc-jit` | どのcodeとbuild処理をbinaryへ含めるか |
| engine capability | `EXECUTION_FEATURE_CAPABILITIES` | 選んだengineは機能を実装済みか |
| program requirement | `ExecutionFeatureRequirement` | このprogramは最低どのversionを必要とするか |

validationはrequirementをcapability tableと照合し、unknown、version不足、deferred、unsupportedを別のerror codeで返します。

```rust
let Some(capability) = capabilities
    .iter()
    .find(|capability| capability.id == requirement.id)
else {
    return Err(ExecutionFeatureRequirementError {
        code: "execution.feature.unknown",
        feature: requirement.id.clone(),
        required_version: requirement.min_version,
        available_version: None,
        support: None,
    });
};
```

unknownを「古いengineでもたぶん動く」と推測せず、fail-closedにします。errorはcodeだけでなくfeature、required/available version、supportを持ち、structured detailsへ投影できます。CLIやIDEはmessage文字列を再parseせず、失敗理由を表示できます。

同moduleにはtarget contract、compatibility、request、outcome、termination、stage timingもあります。runtime operation tableとdirect native symbol tableもここにあります。共通点は、engineごとに再定義すると意味がずれる実行語彙であることです。subprocess起動、cache、ORC materialization、Wasm instance生成は`reml_execution`側が所有します。

契約testが通ることは、各engineでprogramが動くことの証明ではありません。契約testは局所的不変条件と拒否理由を証明し、engine integration testは実装routeを証明します。次のユニットでは、標準API、native embedding、Wasm/WASIでも同じ分離がどう使われるかを確認します。

### stdlib surfaceは公開から実行までを一行で追う

標準APIには複数の「正本」があるように見えますが、役割は異なります。`stdlib_api`はchecked-in manifestの正準path、category、target availabilityを読みます。`stdlib_surface`は一つのmemberについて、frontend owner、stability、spec owner、signature、arityを結びます。runtime symbol、checked ABI symbol、required feature、native fallbackも同じ行へ置きます。`stdlib_typed_contract`と`stdlib_route_coverage`は、型表面とengine別の実装・証拠をchecked projectionとして照合します。

projectionは言語仕様の第二正本ではありません。正準manifest、frontend surface、MIR、runtime、LLVMの間でdriftを検出するための機械可読snapshotです。一つの層だけが成功した状態を「公開current」と誤認しないため、unsupported、not audited、plannedといった状態も残します。

`validate_surface`は空field、IDやsymbolの重複、unknown signature、arity mismatchを拒否します。`signature_arity_drift_is_rejected`は件数だけでなく、signatureが要求する引数数との意味的な対応を検査します。ただし、実際のruntime symbolがlink可能であることまでは証明しません。それにはconsumer側のbuild・link・execution証拠が必要です。

`StdApiStability`、required feature、Cargo featureも別概念です。stabilityは利用者への公開段階、required featureは実行routeが要求する能力、Cargo featureはRust build graphの選択です。三つを一つのbooleanへ潰すと、「APIは見えるが当該targetでは未実装」「codeはcompile済みだがexperimental opt-inが必要」という状態を表せません。

### native embeddingはunsafeを効果と段階へ分解する

`native_embedding.rs`はinline assemblyとLLVM IR embeddingについて、capability IDとstageを表にします。primary effect、auxiliary effect、runtime effectも分けて記録します。native codeを実行するmoduleではありません。frontend validationとruntime policyが同じeffect vocabularyを参照するための契約です。

「unsafeを宣言すればすべて許可する」と単純化せず、構文固有のprimary effectと、security・auditの横断scopeを分けます。両capabilityをexperimentalとして持つことは、すべてのengineで実行可能という意味ではありません。宣言、検証、lowering、runtime policyの各段階を別々に確認します。

### Wasm/WASIは生成後の表面も閉じる

`wasm_artifact.rs`のmanifestはtarget contract、artifact kind、entry model、toolchain、digestを持ちます。imports、exports、capabilities、validation結果、sizeも記録します。`validate`はJSONをdeserializeできたことだけでは受理しません。schema、target、kind、entry、validation flag、size budget、digest、sorted uniqueな表面を検査します。

Core moduleの1 MiB、componentの4 MiBというbudgetは、Wasm規格そのものの上限ではなくReml契約のpolicyです。imports、exports、capabilitiesをsorted uniqueにするのは、順序差を意味差として扱わず、再現可能なmanifestとcache keyを作るためです。

`wasi_capability.rs`はactual component importを宣言capabilityへ対応させます。たとえばfilesystem importはpreopen capabilityを要求し、未知interfaceは空の代替候補となって拒否されます。ambient authorityを暗黙に足さないfail-closed設計です。

`wasi_async.rs`はfutureやstreamの`Pending`、`Ready`、`Cancelled`、`Dropped`を状態として持ち、二重resolve、capacity超過、終了後のpushを拒否します。さらにhost互換性の条件を満たすまでWASI P3 profileをreadyにしません。WasmtimeがCargo dependencyに存在することと、Remlが当該profileを正式提供することを分けています。

`wasm_component.rs`はRemlのcomponent type、record・variant・enum・flags、resource ownership、WIT名変換を定義します。internal/unstable typeをcomponent boundaryへ出さず、名前を正準形式へ変換します。execution implementationがWITを生成するときに、型mappingを独自定義しないための語彙です。

### 新しい契約群は証拠の意味を固定する

現行の25 moduleには、基準稿以後に追加された役割もあります。`measurement`は同一のsource・artifact・request・profile・engine・host identityに対する有界sampleを集約します。`promotion`はartifact digestとgate evidence、期限付きwaiverを照合し、unknownや期限切れを成功へ丸めません。

4種類のroute moduleは、非同期、公開実行、network/data、parse operationの行列をchecked dataとして読みます。行列にpathがあるだけでは証拠の内容まで真とは限りませんが、operation、engine、target、availability、fixture、evidence pathの対応が崩れたことを早い段階で検出できます。契約層が扱うのは「成功した」という物語ではなく、「どのidentityに対する何段階の証拠か」です。

現行contracts crateには76件の`#[test]`があります。この数は将来変わるため、品質指標として固定しません。重要なのはnegative testを探し、何をfail-closedにしているかを読むことです。契約testがgreenでもconsumer全体の動作は保証されません。局所validation、projection整合、consumer integration、実機traceを証拠段階として分けます。

ここまでの共通原則は、成功形を列挙するだけでなく、似ているが不正な組合せを型・状態・stable errorで閉じることです。次章では、frontend ASTを所有せずにproject indexとarchitecture policyを共有する`reml_syntax`を読みます。

<a id="syntax-boundary"></a>

## 7. syntax crateはfrontend ASTを所有しない

<!-- walkthrough -->

`reml_syntax`は「parserをもう一つ実装したcrate」ではありません。現行manifestの通常依存はserdeだけで、featureもtarget固有依存もありません。crate rootが公開するのは`index`と`architecture`の二つのmoduleです。前者はsourceからproject index用の軽量データを作り、後者は複数fileのmodule graphを集約し、architecture policyを評価します。

ここでの中心となる問いは、なぜfrontend parserのASTを直接受け取らないのかという点です。`index.rs`には二つの入口があります。

```rust
pub fn extract_project_items(source: &str, path: &str) -> SyntaxIndexFile;

pub fn extract_project_items_from_ast(
    source: &str,
    input: SyntaxAstIndexInput,
) -> SyntaxIndexFile;
```

第一の入口はsource textをheuristicに走査します。第二は`SyntaxAstIndexInput`という所有DTOを受け取ります。このDTOにはmodule name、import、symbol、byte spanがありますが、`reml_frontend::parser::ast::Module`は含まれません。frontend側の`parser/index_adapter.rs`がASTを知るownerとなり、`syntax_index_input_from_module`で軽量DTOへ変換します。

```mermaid
flowchart LR
    Text["source text"] --> Heuristic["heuristic extractor"]
    AST["frontend parser AST"] --> Adapter["frontend index_adapter"]
    Adapter --> DTO["SyntaxAstIndexInput"]
    DTO --> Parsed["AST index extractor"]
    Heuristic --> Index["SyntaxIndexFile"]
    Parsed --> Index
    Index --> Graph["architecture graph / IDE index"]
```

この境界により、syntax crateはfrontend ASTのvariant追加、type checker、runtime/native buildを直接引き込みません。frontendがadapterを更新する責任を持ちます。一方、executionのarchitecture commandやIDE indexは、同じ`SyntaxIndexFile`のconsumerになれます。軽量化の代償として、adapterで情報を落とす可能性があるため、DTOの表現力と変換testが重要です。

### parse stateは確度を隠さない

`extract_project_items`の結果は`SyntaxParseState::Heuristic`、AST入力の結果は`Parsed`です。ただし、公開architecture走査ではparserがrecoveryした場合を`Partial`、値を作れなかった場合を`Failed`へ上書きします。heuristic fallbackでsymbolを拾えたからといって、parse成功にはしません。

```text
parse成功              -> Parsed
値は得たが回復・診断あり -> Partial
値を得られない          -> Failed
parserを使わない抽出     -> Heuristic
```

`SyntaxIndexFile`にはdiagnosticsもありますが、fieldがあることと、すべてのproducerが詳細を埋めることは別です。syntax errorの生成ownerはfrontendです。consumerはparse stateを見て、確定情報として使えるか、補助表示に留めるかを判断します。

### architecture moduleはgraphを集約しpolicyを評価する

`architecture.rs`はfilesystemを走査せず、`Vec<SyntaxIndexFile>`を受けてproject graphを組み立てます。moduleを正準順に並べ、重複moduleをproblemにし、dependency edgeを解決します。全fileが`Parsed`で問題がない場合だけgraphを`Complete`にします。

policyにはdefault action、layer、allow/deny rule、期限付きexceptionがあります。`strict_parse`のとき不完全なindexを成功へ丸めず、期限切れexceptionや不正なselectorも問題として返します。filesystemの深さ・file数・size制限、symlink回避、parser起動は`reml_execution::architecture`側の責任です。ここでも「値を評価する純粋寄りの境界」と「I/Oを行うowner」を分けています。

### 位置とscopeは軽量contractとして残す

`SyntaxLineMap`はbyte offsetを1-basedのline/columnへ投影する材料を提供し、AST extractorが表示位置へ変換します。scope helperはlocal bindingの有効範囲を推定します。ただしLSPのUTF-16位置変換や全request処理を所有するわけではありません。byte span、表示位置、editor protocol位置を一つの数値として扱わないことが大切です。

現行syntax crateには11件の`#[test]`があります。heuristic symbol/dependency、AST入口、line map、namespace、local scopeに加え、architecture graph、policy、期限切れexceptionなどを確認します。この件数はスナップショットであり、品質目標ではありません。frontend adapter、executionのfile走査、IDE consumerには別のtestがあります。

新しいAST declarationをindexへ出すときは、syntax crateへfrontend ASTをimportしません。まず軽量DTOで必要情報を表せるかを決め、frontend adapterを更新し、heuristic経路にも同じsymbol classが必要かを判断します。二経路の結果を完全一致させる必要はありませんが、parse state、namespace、位置、および情報を落とした理由を明示します。

この章の要点は、小さなcrateが「簡易parser」なのではなく、parser所有権から独立したindexとarchitecture判断の境界だということです。次章では、同じ名前でもpackageごとに意味が異なるCargo featureを、build graphの入力として読みます。

<a id="feature-resolution"></a>

## 8. Cargo featureは能力名ではなくbuild graphの入力である

<!-- walkthrough -->

Cargoの**feature**は、packageのconditional compilationとoptional dependencyを選ぶ名前付き集合です。原則としてadditiveに設計され、dependency graphの複数箇所から要求されたfeatureはunionされます。排他的な実行modeのswitchとして設計すると、別のconsumerが同時に有効化したとき矛盾しやすくなります。

Remlのmanifestには、optional dependencyを開くfeature、sourceの`cfg`だけを開く空feature、複数featureを束ねるbundle、旧名を保つaliasがあります。右辺の長さだけではbuildへの影響を判断できません。

### frontendではpackage namespaceを分けて読む

frontendの現行定義は次のとおりです。

```toml
[features]
default = []
schema = ["schemars"]
time = []
metrics = []

[dependencies]
schemars = { version = "0.8", optional = true, features = ["uuid1"] }
reml_runtime = { path = "../runtime", features = ["metrics"] }
```

`schema`はoptional dependencyのschemarsを有効にし、diagnostic modelなどの`JsonSchema` deriveを開きます。`time`とfrontend自身の`metrics`は現行sourceには対応する`cfg(feature = ...)`が見当たらないため、manifest上は選択できますが、現時点では実質的なcode差を確認できない予約面です。「空配列なら必ずsourceを切り替える」とは限りません。

一方、frontendからruntimeへのdependency edgeは常に`reml_runtime/metrics`を要求します。これは`reml_frontend/metrics`とは別packageのfeatureです。同じ綴りでもnamespaceは異なり、明示的な転送定義がなければ自動連動しません。現在はfrontend自身のfeatureを選ばなくても、このdependency closure内のruntimeではmetricsが有効になります。

### runtimeではbundleを展開する

runtimeのfeature graphには次の関係があります。

```toml
default = ["iter_ffi_exports"]
wasm_plugin_host = ["dep:wasmtime"]
decimal = ["rust_decimal"]
bigint = ["num-bigint"]
ratio = ["num-rational", "bigint"]
numeric = ["decimal", "bigint", "ratio", "metrics"]
"experimental-migration" = ["experimental_migration"]
```

`numeric`を選ぶとdecimal、bigint、ratio、metricsが有効になり、ratioからもbigintが要求されます。Cargoは集合をunionするため重複要求は問題になりません。`wasm_plugin_host`はoptionalなWasmtimeとplugin bridge codeを開き、対応するintegration testにも`required-features`が指定されています。

hyphen付き`experimental-migration`はunderscore版`experimental_migration`へのcompatibility aliasです。削除時はmanifestだけでなく、CLI、document、CIの`--features`指定も検索します。aliasがあることと、二つの独立実装があることを混同しません。

`io`、`path`、`async`、`prelude`のように、feature定義の右辺が空でもsource側の`cfg`を開くものがあります。逆にmanifestへ名前が残っていてもsource側の条件分岐がなければno-opになり得ます。feature監査では定義と`cfg`使用箇所を往復します。

### runtime/ffiのbundleはlink前提も増やす

`reml_runtime_ffi`の`runtime_support`はschemars、sha2、wasmtime、uuid、unicode-ident、`link_runtime`、`prelude`を束ねます。optional Rust libraryだけでなく、`link_runtime`を通じてbuild scriptのlink処理も開きます。

したがってbundleは単なる便利な別名ではありません。compileするcrate、生成・探索するartifact、linkerへ渡すlibrary、最終binaryの利用可能APIまで変え得ます。`runtime_support`の検証には`cargo metadata`だけでなく、feature付きcompileとlink環境の確認が必要です。

### 空のorc-jitは外部buildを開く

executionの定義は`orc-jit = []`ですが、影響は小さくありません。Rust sourceの`cfg(feature = "orc-jit")`がORC経路を開きます。package rootの`build.rs`も`CARGO_FEATURE_ORC_JIT`を見て、C++ bridgeやLLVM関連の処理を選びます。

```mermaid
flowchart TD
    Select["--features orc-jit"] --> Env["CARGO_FEATURE_ORC_JIT=1"]
    Env --> Build["execution/build.rs"]
    Env --> Rust["cfg(feature = orc-jit)"]
    Build --> External["LLVM / C++ toolchain / native archive"]
    Rust --> Engine["ORC code path"]
    Default["default features"] --> Early["build.rsの非ORC経路"]
```

feature配列が空なのは、別のCargo featureやoptional dependencyへ展開しないという意味です。build script、`cfg`、外部toolchainへの影響がないという意味ではありません。本冊で確認済みなのはdefault構成の拒否経路までで、feature有効時の成功をここでは保証しません。

### compile、engine、programの三段Gateにする

Cargo featureとruntime capabilityも別です。binaryへORC codeが含まれていても、engine capability tableでprogram requirementがunsupportedなら契約検査が拒否します。逆にprogramが単純でも、engine codeをcompileしていなければそのengineを選べません。

| Gate | 確認する問い | 主な証拠 |
| --- | --- | --- |
| compile-time availability | codeとdependencyがbuildへ含まれるか | `cargo metadata`、feature付きcheck/test |
| engine-level support | engineが当該機能を実装済みか | descriptor、integration test、self-check |
| program requirement | programが要求するversionを満たすか | execution validation、失敗code |

`cargo metadata`はfeature graphとrequired targetを示します。ただし、conditional sourceのcompile、external toolの存在、native link、runtime availabilityまでは証明しません。検証はmetadata、feature付きcompile/test、build scriptの外部前提の順に深めます。最後にbinary inspectionやintegration traceを確認します。

この章の要点は、feature名を利用者向け能力名として直読せず、`package/feature`というbuild graphの入力として読み解くことです。空featureでも`cfg`やbuild scriptを開き、同名featureでもpackageが違えば別物です。次章では、同様に多義的な`target`を五つの層へ分解します。

<a id="target-five-layers"></a>

## 9. 「target」という語を五つの層へ分解する

<!-- walkthrough -->

compilerの議論では`target`という語が頻出します。しかし、Cargoの生成単位、Rustの実行先、build scriptを動かすmachine、Remlのartifact family、実行契約は別物です。「target依存」とだけ書くと、どの段階の分岐か分かりません。ここでは五つの層へ分けます。

### 1. Cargo targetは生成単位である

Cargoのtargetはlibrary、binary、test、benchmark、custom buildなど、package内の生成単位です。manifestの`[lib]`、`[[bin]]`、`[[test]]`やmetadataの`kind: custom-build`が該当します。CPU architectureとは直接関係しません。「どのcrateをcompileし、どのtest binaryを実行するか」というbuild graph上の対象です。

### 2. Rust target tripleは生成物の実行先を表す

`aarch64-apple-darwin`や`x86_64-unknown-linux-gnu`は、architecture、vendor、OS・environmentを組み合わせたtoolchain文字列です。Cargoはbuild scriptへ`TARGET`環境変数として渡します。cross compileでは、生成物を作るmachineと生成物が動く環境が異なります。

### 3. hostはbuild処理を実行する側である

build scriptやproc macroは通常host用にcompileされ、host上で実行されます。Cargoは`HOST`も渡します。build script内の`cfg!(target_os = "macos")`は、そのbuild script自身をcompileしたときのcfgです。cross compile時のtarget OSを知りたいなら、`TARGET`や`CARGO_CFG_TARGET_OS`との違いを確認しなければなりません。

native buildではhostとtargetが一致し、混同が表面化しにくくなります。macOS hostからLinux artifactを作るときに`cfg!(target_os = "macos")`でlink flagを選べば、target用ではなくhost用の判断になる可能性があります。

### 4. CanonicalTargetはRemlのartifact familyである

`reml_contracts::cli::CanonicalTarget`は三値へ閉じています。

```rust
pub enum CanonicalTarget {
    Native,
    Wasm32UnknownUnknown,
    Wasm32Wasip2,
}
```

これはRust tripleの全種類をenum化したものではありません。利用者が選ぶReml artifact familyです。`Native`だけではx86_64かAArch64かは決まりません。Wasmの二値はcore moduleとWASI componentの環境差へつながります。

`TargetSelector`はcanonical値だけでなく`NamedProfile`と`TargetJson`も保持します。入力由来を解決前に捨てず、`--target`と`--target-json`の同時指定はconflictとして拒否します。指定なしは`Native`です。

### 5. execution contractはcross productを閉じる

`ExecutionTargetContract`はcanonical targetだけでなく、architecture、environment、artifact kindを別fieldへ分けます。entry modelとhost profileも独立した軸です。各enum variantが個別に妥当でも、組合せが妥当とは限りません。

```rust
match (
    self.canonical_target.as_str(),
    self.architecture,
    self.environment,
    self.artifact_kind,
    self.entry_model,
    self.host_profile,
) {
    ("wasm32-unknown-unknown", Wasm32, Unknown,
     CoreModule, Reactor, None | Wasmtime | Browser) => Ok(()),
    ("wasm32-wasip2", Wasm32, WasiP2,
     Component, Reactor | Command, None | Wasmtime) => Ok(()),
    _ => Err("execution.target.combination_unsupported"),
}
```

実sourceではenum qualifierを省略していません。またnativeはx86_64またはAArch64、native environment、native executable、native main、none/native hostという組合せを受理します。wasm32-unknown-unknownにcommand entryを付ける、WASI P2 componentをBrowser hostへ載せる、といった未承認cross productはfail-closedになります。

`TargetProfileDocument`はschema、profile ID、canonical target、stdlib version、runtime revision、capability配列を持ちます。profile IDは英数字と`-_.`だけを許し、`../edge`や`nested/edge`を拒否します。consumerがprofile nameをfile探索へ使う場合のpath traversalを局所契約で防ぎます。capability配列もstrict昇順を要求し、重複や順序差をcanonicalとはみなしません。

```mermaid
flowchart TD
    CargoTarget["Cargo target\nlib / bin / test / custom-build"]
    Triple["Rust TARGET triple"]
    Host["build host\nHOST / build-script cfg"]
    Canon["Reml CanonicalTarget"]
    Exec["ExecutionTargetContract\narch + env + artifact + entry + host"]
    Profile["TargetProfileDocument\nrevision + capabilities"]
    Triple --> Exec
    Canon --> Exec
    Profile --> Canon
    Host -->|toolを実行| CargoTarget
```

図の辺は一対一変換ではなく、判断に使う関係です。named profileのcapabilityがCargo featureを自動選択するとは限りません。execution contractがWasmtime hostを受理しても、Wasmtime dependency、target用toolchain、runtime availabilityは別のGateです。

新しいtarget対応を追加するときは、五層を順に問います。新しいCargo binaryを作るのでしょうか。Rust tripleを増やすのでしょうか。cross compileするbuild scriptを直すのでしょうか。CanonicalTargetを増やすのでしょうか。executionの組合せとprofile capabilityを増やすのでしょうか。Linux/AArch64 native対応だけなら、`CanonicalTarget::Native`を増やさず、build scriptとnative toolchainの対応だけが必要な場合もあります。

`cfg(test)`も検索上はtarget cfgに見えますが、production OS対応の証拠ではありません。`rg cfg`の件数を機械的にtarget support数へ変換せず、どの層の条件分岐かを分類します。次章では、この区別を使ってhost上で動くbuild scriptを読みます。

<a id="build-script-model"></a>

## 10. build scriptはhostで動き、Cargoへ命令を書く

<!-- walkthrough -->

package rootの`build.rs`はlibrary sourceの一部ではありません。Cargoがpackage本体より先にhost用binaryとしてcompileし、実行する**build script**です。標準出力へ`cargo:` directiveを書くと、再実行条件、link search path、library、link argumentなどをCargoへ伝えます。通常のlogに見えても、stdoutはCargoとのprotocol channelです。

Reml compiler配下には三本あります。

| path | 生成・選択責任 | 有効になる条件 |
| --- | --- | --- |
| `compiler/execution/build.rs` | ORC bridgeをcompileし、runtime artifactを組み合わせる | scriptは毎回起動、full pathは`orc-jit`時 |
| `runtime/build.rs` | CMakeでnative runtime archiveを生成する | runtime packageのbuild時に常時 |
| `runtime/ffi/build.rs` | source tree側の既存archiveを選んでlinkする | full pathは`link_runtime`時 |

`compiler/contracts/src/build.rs`は対象外です。library moduleであって、Cargoが自動実行する位置ではありません。pathだけで判断せず、package root、manifestの`build`、metadataの`custom-build` targetを照合します。runtimeはmanifestに明示しなくてもrootに`build.rs`があるため、Cargoの規約でcustom build targetになります。

### 入力はsourceだけではない

Cargoは`CARGO_MANIFEST_DIR`、`OUT_DIR`、`PROFILE`、`TARGET`、`CARGO_FEATURE_*`などを渡します。RemlのscriptsはさらにCMake、`LLVM_CONFIG`、`CXX`、PCRE2、vcpkg、toolchain file、既存archiveやdynamic libraryを読みます。

入力として読む環境変数やfileは、`rerun-if-env-changed`と`rerun-if-changed`へ対応させます。対応が欠けると、入力が変わってもCargoがscriptを再実行せず、古いartifactを成功成果物として使う恐れがあります。directiveはperformance hintだけでなく、incremental buildの正しさに関わります。

`OUT_DIR`はpackage、target triple、profileなどに紐づくCargo管理の生成領域です。runtimeはその下の`native-build`へCMake outputを作り、executionはORC objectとfiltered archiveを置きます。source treeへ生成物を置くとdirty worktreeや並行build衝突が起きやすいため、通常は`OUT_DIR`が安全です。ただしruntime/ffiは既存の`runtime/native/build`を参照し、生成を`OUT_DIR`へ閉じません。この違いは後の章で扱います。

### compile、link、loadを分ける

build scriptが出すlink directiveには役割の違いがあります。

```text
cargo:rustc-link-search=native=/path/to/lib
cargo:rustc-link-lib=static=reml_runtime
cargo:rustc-link-lib=dylib=pcre2-8
cargo:rustc-link-arg=-Wl,--whole-archive
```

link search pathはlibraryを探すdirectory、link libraryは名前付きlibrary、link argumentはlinkerへ直接渡すflagです。static archiveでは順序が意味を持つ場合があります。linkerが必要なmemberだけを取り出すため、後から現れたundefined symbolのために前のarchiveへ戻らないtoolchainもあります。

`--whole-archive`やmacOSの`-force_load`は全memberを取り込み、symbol pruningを防ぎます。その代わり重複symbolや初期化副作用の可能性が増え、binary sizeも大きくなります。強制loadは「linkを確実にする魔法」ではなく、ownershipと重複を理解して使うlink policyです。

static libraryはobject群をlink時に成果物へ取り込みます。dynamic libraryは実行時loaderが別fileとして読みます。ORC経路はC native archiveをforce-loadし、Rust runtime dynamic libraryも必要とします。同じ「runtime」という名前でも別artifactです。

**rpath**はdynamic libraryの実行時探索pathです。build時のlinkに成功しても、起動時にdylibやsoを発見できなければengineは動きません。したがってcompile、static/dynamic link、runtime loadを別Gateにします。

### failure ownerはsource diagnosticより手前にある

build scriptは外部commandを起動できない、versionが違う、archiveがない、link flagが不正、といった理由でCargo buildを止めます。この時点ではReml compiler binary自体が完成していないため、source program向けのstructured diagnostic envelopeへ到達しません。Cargo/build script、external tool、linker、dynamic loaderのどこが失敗ownerかを分けます。

```mermaid
sequenceDiagram
    participant Cargo
    participant Build as build.rs on host
    participant Tool as CMake / clang / ar / llvm-config
    participant Rustc
    participant Linker
    Cargo->>Build: env + feature + TARGET + OUT_DIR
    Build->>Tool: configure / compile / archive
    Tool-->>Build: status + generated files
    Build-->>Cargo: rerun / link directives
    Cargo->>Rustc: package targetをcompile
    Rustc->>Linker: objects + directives
    Linker-->>Cargo: artifactまたはlink failure
```

build scriptはtarget artifact上で動くのではなく、host上でtarget用toolを起動します。cross compileではhost用`cfg!`、target triple、C compiler、sysroot、archive形式を明示的に調停する必要があります。次の三章では、同じmodelを三本のscriptへ当てはめます。

<a id="execution-orc-build"></a>

## 11. execution build script: 空featureがC++とLLVMを呼び込む

<!-- walkthrough -->

`reml_execution`は`build = "build.rs"`を明示し、default featureと`orc-jit`の右辺をどちらも空にしています。それでも`orc-jit`のbuild影響は大きくなります。build scriptは毎回起動しますが、最初に再実行条件を出し、featureがなければ戻ります。

```rust
println!("cargo:rerun-if-changed=src/orc_bridge.cpp");
println!("cargo:rerun-if-env-changed=LLVM_CONFIG");
println!("cargo:rerun-if-env-changed=REML_ORC_NATIVE_ARCHIVE");
println!("cargo:rerun-if-env-changed=REML_ORC_RUNTIME_DYNAMIC");
if env::var_os("CARGO_FEATURE_ORC_JIT").is_none() {
    return;
}
```

default buildではLLVM検出、archive加工、C++ compile、native link directiveの出力を行いません。binary側もORCを利用可能と偽りません。`reml_orc_executor --self-check`はfeature無効時に`execution.jit.orc_unavailable`を出し、exit 125になります。compileできたこととengineがavailableであることを分けています。

### 前提artifactを二種類に分ける

featureを有効にすると、最初に`llvm-config --version`を実行します。19系かつminor 1以上でなければ停止し、LLVM 18、19.0、20を推測で受け入れません。

次に二種類のruntime artifactを要求します。

- native archive: C bootstrap/runtime object群です。
- runtime dynamic library: Rust runtimeのcdylibです。

どちらも環境変数でpathを上書きできます。未指定時はrepository内の既定pathを使い、fileがなければassertします。native archiveだけ作る、Rust cdylibだけ作る、という状態ではORCのsymbol契約を満たしません。

### archiveをfilterしてABI ownerを一つにする

`filtered_native_archive`はnative archiveを`OUT_DIR`の一時directoryへ展開し、現行実装では名前に`parse_stub`を含むobjectを除外して再archiveします。標準parse handle ABIの正本はRust dynamic runtimeにあるため、C bootstrap stubをforce-loadすると同名symbolが別layoutを扱う危険があるからです。

基準稿では`source_metadata`も除外すると説明していましたが、現行の`excluded_objects`は`parse_stub`だけです。ここはsourceへ同期しました。object名をsortして再archiveするため、filesystem列挙順の差も減らします。ただし残存objectが空かどうかを個別には検査せず、archive toolのstatusまたは後続linkが失敗を示します。

### C++ bridgeとLLVM link flagを組み立てる

`orc_bridge.cpp`は`llvm-config --cxxflags`を使ってcompileします。Windowsではclang-clと`.obj`・`.lib`を使い、それ以外ではclang++、`-fPIC`、`.o`・`.a`を使います。macOS hostでは`xcrun --show-sdk-path`を呼びます。bridge archiveの完成後も、LLVM system libraryと二種類のruntime artifactのlinkが残ります。

LLVMのlink flagsは空白で分割し、`-L`、`-l`、framework、`-Wl,`、Windows `.lib`をCargo directiveへ変換します。完全なshell parserではないため、quoteを必要とするpathなどの可搬性は未検証です。source walkthroughから全installation layoutでの成功までは主張しません。

platformごとの最終処理は大きく異なります。

| platform | 主な処理 |
| --- | --- |
| Windows | import library、`/WHOLEARCHIVE`、export列挙、PCRE2、system library、DLL配置 |
| macOS | dynamic runtime、`-force_load`、rpath、framework、C++、PCRE2 |
| Linux | dynamic runtime、`--whole-archive`、rpath、stdc++、PCRE2 |

それ以外のOSではpanicします。Windows判定の一部は`TARGET`文字列を使いますが、default artifact名、macOS SDK、最終platform分岐にはhost側を表し得る`cfg!(target_os)`も使われています。hostとtargetが異なるcross compileの一貫性には、追加検証が必要です。

```mermaid
flowchart TD
    Feature{"orc-jit enabled?"}
    Feature -- no --> Return["rerun directive + return"]
    Feature -- yes --> LLVM{"LLVM 19.1+?"}
    LLVM -- no --> Fail1["version assert"]
    LLVM -- yes --> Artifact{"C archive + Rust dylib?"}
    Artifact -- no --> Fail2["artifact assert"]
    Artifact -- yes --> Filter["parse_stubを除外して再archive"]
    Filter --> CXX["orc_bridge.cppをcompile"]
    CXX --> Link["platform別link + runtime配置"]
```

scriptはruntime dynamic libraryを`OUT_DIR`へcopyし、Windowsではprofile directoryにもDLLをcopyします。一部のcopy errorは捨てられるため、失敗の検出がruntime load時まで遅れる可能性があります。再現なしにbugとは断定しませんが、build時からload時へdiagnosticが遅れる境界として監査対象になります。

現行execution sourceには101件の`#[test]`がありますが、件数は品質目標ではありません。本章で再確認したのはsourceとdefaultのunavailable契約です。`orc-jit`有効時の成功はLLVM 19.1、native archive、Rust dynamic runtime、platform libraryを必要とするため、この章の証拠から全platformでの成功を保証しません。

<a id="runtime-native-build"></a>

## 12. runtime build script: CargoからCMakeへ渡る

<!-- walkthrough -->

runtime manifestはRust libraryを`rlib`、`cdylib`、`staticlib`として作ります。同時にrootの`build.rs`がCMakeを起動し、C native runtime archiveを生成してlinkします。native build全体を無効にするCargo featureは現行にはありません。そのためruntimeを通常依存に持つfrontendのbuildも、native toolchainやPCRE2の影響を受けます。

### source、生成先、targetを分ける

入口は三つのpathとtargetを作ります。

```rust
let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
let native_dir = manifest_dir.join("native");
let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
let target = env::var("TARGET").unwrap_or_default();
let native_build = out_dir.join("native-build");
```

sourceは`runtime/native`、生成先はCargoの`OUT_DIR/native-build`、platform判断はRust target tripleです。CMake generatorは`REML_CMAKE_GENERATOR`で上書きでき、既定はNinjaです。Cargo profileが`debug`ならCMake Debug、それ以外はReleaseへ丸めます。

configureには`BUILD_TESTING=OFF`、`REML_RUNTIME_ENABLE_DEV_STUBS=OFF`、`REML_RUNTIME_RUST_EMBEDDED=ON`を渡します。Cargo buildへC側のunit testを混ぜず、development stubを切り、Rustのstrong exportと結合する構成です。

### toolchainの自動検出範囲を限定する

PCRE2は`PCRE2_PREFIX`を優先し、なければ代表的なHomebrew pathを探します。`CMAKE_PREFIX_PATH`と`CMAKE_TOOLCHAIN_FILE`も渡せます。Windows MSVCではcl.exeとvcpkgを補助し、Apple targetではtripleからx86_64またはarm64をCMakeへ指定します。

ただしRustの`--target`だけでC compiler、sysroot、target library探索が自動的に一致するわけではありません。CMake toolchain fileはその情報を渡す入口です。scriptはAppleとWindowsの一部を補助しますが、全cross targetのmappingを持ちません。

### configure、archive、final linkを別Gateにする

CMake configureまたはbuild commandを起動できなければpanicし、非0 statusの場合も説明付きで停止します。build targetは`reml_runtime`です。期待されるarchiveはWindowsで`reml_runtime.lib`、それ以外で`libreml_runtime.a`です。commandが成功してもfileがなければ別にpanicします。target名やoutput directoryのdriftをfinal linkerより前に検出できます。

生成後はlink search pathとstatic `reml_runtime`をCargoへ渡します。WindowsではPCRE2 searchとdynamic linkを追加します。macOSとLinuxではsource metadataの5 symbolをruntime cdylibから公開するlink argumentも出します。C archiveをRust artifactへ入れるだけでなく、外部可視symbol contractをplatform linkerへ伝えます。

```mermaid
flowchart LR
    Cargo["runtimeをbuild/test"] --> Script["runtime/build.rs"]
    Script --> Configure["CMake configure\nstubs off / Rust embedded"]
    Configure --> Build["CMake --build reml_runtime"]
    Build --> Archive["libreml_runtime.a / .lib"]
    Archive --> Final["Rust rlib / cdylib / staticlib"]
    Target["TARGET triple"] --> Configure
    PCRE2["PCRE2 / vcpkg"] --> Configure
    Target --> Export["platform別metadata export"]
    Export --> Final
```

### 過去のlink failureを正しい段階へ置く

履歴上、C native consumerが要求する7つのFiber監査hookがfinal linkで未解決になった事例がありました。これはCMake configure failureではありません。CMakeはarchiveを生成し、build scriptがfileを確認した後、Rust test binaryの最終linkで失敗したものです。

現行実装ではnative-only consumer向けにGCC/Clangのweak no-op fallbackをarchiveへ含め、Rust runtimeを同時にlinkするとstrong Rust exportが上書きします。MSVCでは`alternatename`経路を使います。「監査を常にno-opにした」のではなく、最終binaryがRust ownerを含むかどうかで同じABI symbolのownerを切り替えます。

failureをconfigure、native compile/archive、Rust compile、final linkの段階に分けると、それぞれ修正ownerが異なります。source programのtype errorとも無関係です。過去の失敗は境界の教材として残しますが、現行で未解決だとは書きません。

build scriptを変更するときは、success pathだけでなく再実行条件も確認します。source/include/CMakeListsの変更、環境変数、target/profileごとのOUT_DIRが監査対象です。cross compiler、static archiveのtransitive dependency、cdylib exportも確認します。次章では、archiveを生成せずsource tree側の既存成果物へ依存するruntime/ffiを比較します。

<a id="runtime-ffi-link"></a>

## 13. runtime/ffi build script: 生成せず、既存archiveを選んでlinkする

<!-- walkthrough -->

runtime/ffiのbuild scriptは短いですが、native artifactのownershipと再現性へ影響します。入口で`CARGO_FEATURE_LINK_RUNTIME`を調べ、featureがなければ戻ります。

```rust
println!("cargo:rerun-if-env-changed=CARGO_FEATURE_LINK_RUNTIME");
if std::env::var_os("CARGO_FEATURE_LINK_RUNTIME").is_none() {
    return;
}
```

feature有効時もCMakeやMakeを起動しません。`CARGO_MANIFEST_DIR`からrepository rootを求め、`runtime/native/build`にある既存archiveを前提にします。これはruntime本体のCargo build scriptが`OUT_DIR/native-build`へ作るarchiveとは別の場所です。

### 生成ownerとlink ownerを分ける

scriptはnativeのMakefile、`src`、`include`、archiveへ再実行条件を出し、source tree側のbuild directoryをlink search pathにします。macOS hostではabsolute archiveを`-force_load`し、それ以外では`static=reml_runtime`を指定します。

archiveの存在を事前assertしないため、欠損はfinal linkerのdiagnosticとして現れます。またmacOS分岐は`cfg!(target_os = "macos")`なので、cross compileではhostとtargetの差を追加確認する必要があります。

`runtime_support` featureは`link_runtime`を含みます。schema、hash、WasmtimeなどのRust dependencyを使うbundleに、source tree側archiveの前提も加わります。`prelude`だけを選ぶ構成とは副作用が異なります。

```mermaid
flowchart TD
    Feature{"link_runtime feature?"}
    Feature -- no --> Return["return"]
    Feature -- yes --> Existing["runtime/native/build"]
    Existing --> Archive["libreml_runtime.a"]
    Archive --> Platform{"build-script hostはmacOS?"}
    Platform -- yes --> Force["-force_load absolute archive"]
    Platform -- no --> Static["static=reml_runtime"]
    Force --> Final["FFI artifactのfinal link"]
    Static --> Final
```

runtime本体は`OUT_DIR`へCMake buildし、そのpackageへlinkします。runtime/ffiは別工程の既存成果物を選びます。execution ORCは既存C archiveをfilterし、C++ bridgeとRust dynamic runtimeも組み合わせます。三本とも「native runtimeを使う」ように見えても、生成責任、cache location、前提artifact、failure stageが異なります。

### 五つのbuild構成を展開する

feature表を理解したかは、具体的なcommandからpackage closureとbuild side effectを予測できるかで確かめられます。以下は時間の測定ではなく、現行manifestとsourceから読む構成mapです。

#### 1. contracts test

```console
cargo test --manifest-path compiler/contracts/Cargo.toml
```

local path dependencyとcustom build targetはありません。serde/serde_jsonとcontractsのlibrary/testがclosureです。現行の76件のtestはMIR、CLI、execution、Wasm/WASIの局所契約を検査します。測定、昇格、route projectionも対象ですが、frontend parser、LLVM、runtime CMake、ORC bridgeは起動しません。

#### 2. syntax test

syntaxはserdeだけに依存し、custom buildとfrontend dependencyを持ちません。現行の11件のtestはindexとarchitecture policyを検査します。frontend AST adapterとの互換性はこのcommandだけでは分からないため、公開DTO変更時はfrontend/execution/IDE consumerのtestを次段階で加えます。

#### 3. frontend default testまたはbuild

frontend自身は`default = []`ですが、通常依存のruntimeへ`features = ["metrics"]`を要求します。`default-features = false`ではないため、runtime側ではdefaultの`iter_ffi_exports`とedge要求の`metrics`が合流します。

frontendへ`--no-default-features`を付けても、無効になるのはfrontend package自身のdefault集合です。runtime build scriptにはnative buildを閉じるfeature checkがないため、CMake、native archive、PCRE2やplatform linkの前提は残ります。入口packageだけを見てpure frontend buildだとは判断できません。

frontend自身のtestではdev-dependencyのruntime/ffiが`prelude`付きでclosureへ入ります。`prelude`は`link_runtime`を含まないため、runtime/ffi build scriptは起動してもearly returnします。`runtime_support`を選ぶ場合とは異なります。

#### 4. execution default test

現行executionはcontracts、frontend、interpreter、LLVM backend、syntaxの5 local normal dependencyを持ちます。基準稿の「frontend/runtimeはRust path dependencyではない」という説明は古いため訂正しました。frontend経由でruntimeがclosureへ入り、runtimeのCMake buildも影響し得ます。

`orc-jit`は無効なので、execution自身のbuild scriptはrerun directive後に戻ります。しかしWasmtime、WASI、WIT/component関連dependencyはoptionalではないため、closureへ入ります。ORC C++ bridgeを作らないことと、execution全体が軽量なpure Rustであることは同じではありません。

#### 5. executionのorc-jit構成

`--features orc-jit`を付けると新しいCargo dependencyは増えませんが、early return以後が開きます。`llvm-config`、clang++またはclang-cl、ar系tool、C native archive、Rust runtime dynamic library、PCRE2、C++/system libraryが必要です。

この集合を**外部closure**と呼びます。Cargo metadataのdependency graphには現れませんが、build成功に必要なtool、file、system libraryです。SBOMや再現手順をCargo dependencyだけで作ると、この前提を落とします。

### 補助比較: runtimeとruntime/ffi

runtime単独へ`--no-default-features`を付けると`iter_ffi_exports`は無効になります。しかしbuild scriptはfeatureで閉じていないため、CMake archiveは生成・linkされます。native build自体をoptionalにするなら、manifestとsource/build scriptを揃えた新しい設計が必要です。

runtime/ffiのdefault構成は`link_runtime`が無効なため戻ります。`--features prelude`も同様です。`--features runtime_support`ではoptional Rust dependencyに加えて`link_runtime`が開き、source tree側archiveが必要になります。同じtestがpreludeだけで通っても、runtime_supportのlink成功までは推測できません。

### metadataからprovenance chainへ進む

Cargo commandの意味は入口packageのfeature表だけでは決まりません。normal/dev dependency、dependency default feature、edgeで要求するfeatureを確認します。続いてcustom buildのfeature判定、optionalでないdependency、Cargo graph外のtoolとartifactを展開します。

**provenance**は、artifactがどの入力と工程から来たかという来歴です。同名binaryでもfeature、target triple、profile、LLVM/CMake/PCRE2 version、native archive、contract schemaが違えば同じ能力を持つとは限りません。実行証拠にはcommitとcommandだけでなく、選択feature、target、外部tool version、参照archive/dylib path、artifact digestを残します。

Cargo metadata、verbose build log、artifact digest、engine self-check、integration traceは互いの代替ではありません。一つのprovenance chainの異なる段階です。次章では、これらの証拠がそれぞれ何を証明し、何を証明しないかを整理します。

## 14. testとmetadataを証拠として読む

sourceが正しく見えても、Cargoが同じgraphを解決するとは限りません。反対にmetadataが妥当でも、source compile、build script、linker、runtime loadが成功するとは限りません。ここでは証拠ごとの射程を揃えます。

### metadataはCargoの解釈を示す

compiler配下の11個のmanifestへ次のcommandを実行し、すべてexit 0でした。

```console
cargo metadata --manifest-path compiler/<crate>/Cargo.toml --no-deps --format-version 1
```

`--no-deps`でも入口packageのdependency宣言、target、feature、manifest path、workspace rootを観測できます。executionとruntimeにはcustom-build targetが現れ、contractsの`src/build.rs`は現れません。runtimeでは`rlib`、`cdylib`、`staticlib`というcrate typeや、test/benchの`required-features`も確認できます。

ただし`resolve`は`--no-deps`によりnullです。registry packageのversion、完全なfeature unification、license/securityを監査するには、完全なmetadataや`cargo tree -e features`が必要です。metadataは「選択可能なgraph」を示すだけであり、external toolchainやlink成功は示しません。

### contracts testは局所的不変条件を示す

現行contracts testは76件です。件数を品質scoreにせず、責任群で読みます。

| 責任群 | 主な確認 | 証明しないもの |
| --- | --- | --- |
| ID/build/CLI | domain分離、build matrix、exit/surface | 実artifact、全binaryの動作 |
| execution/MIR | schema、target、feature、wire roundtrip | 全engineの実行成功 |
| stdlib/native | manifest、arity、route projection、effect | native symbolのlink・実行 |
| Wasm/WASI | size/surface、capability、state、WIT mapping | 全hostでのinstantiate |
| measurement/promotion | identity、oracle、evidence、waiver | benchmarkの代表性、publish実行 |
| route matrix | operation/engine/fixture/evidence pathの対応 | evidence file内容の真偽そのもの |

negative testは、何をfail-closedにするかを示します。producerが常に正しい値を作ること、consumerが全fieldを意味どおり使うこと、external link/runtimeが成立することは横断testやtraceで確かめます。

### syntax testは軽量境界とpolicyを示す

現行syntax testは11件です。heuristic/AST index、line map、namespace、local scopeを検査します。architecture graph、layer policy、期限切れexception、incomplete parseも対象です。AST入口testはfrontend parserへ依存せずDTOを直接構築するため、境界の独立性も示します。

しかしfrontend adapterが全AST declarationを正しく投影するか、executionがfilesystemを安全に走査するか、IDEがUTF-16位置へ正しく変換するかは別ownerです。syntax testだけではconsumer接続を保証しません。

### execution testとORC self-checkは段階が違う

現行execution sourceには101件の`#[test]`があります。さらにbinary/CLI integrationがあります。default suiteはproject transaction、artifact validation、target resolver、WASIを検査します。outcomeとORC policyも対象ですが、`orc-jit` feature付きC++ bridgeのlinkを必ず通るわけではありません。

feature無効の`reml_orc_executor --self-check`はexit 125と`execution.jit.orc_unavailable`を返します。これはfalse successやsilent fallbackをしない証拠です。ORC実装全体が壊れている証拠でも、feature有効時の成功の証拠でもありません。

### 過去のfailureと現在の結果を分ける

runtimeでは過去の固定baselineにFiber監査hookのfinal link failureがありました。現在はweak fallbackとstrong Rust ownerの構成で解消されています。履歴を削る必要はありませんが、「過去に失敗した」と「現在も失敗する」を混同してはいけません。

failure記録にはcommit、command、feature、target、最初の失敗Gate、stdout/stderr、artifact有無を残します。改善後は別の再実行結果として保存し、過去の観測を書き換えません。証拠は現在値だけでなく、どの版に対する事実かを含みます。

### 証拠を階層として選ぶ

```text
manifest source      宣言した依存・feature・target
Cargo metadata       Cargoが解釈したpackage graph
unit test            局所的不変条件とnegative case
integration/CLI test component・process境界
build/link log       external tool、archive、link結果
self-check/trace     load、availability、実行結果
artifact digest      観測した生成物のidentity
```

上位の証拠がないときに、下位の証拠で代用しません。`orc-jit`がmanifestにあり、build.rsが妥当に見え、policy testがgreenでも、featureを有効にしたbinaryのlinkとself-checkの成功とは別です。反対に、default self-checkが125を返しても、意図したfeature gateは正常に働いています。

ABI inventoryも同じ考え方です。symbol名だけでなくdirection、calling convention、parameter/resultを追います。allocator/destructor、nullability、transfer、header/Rust/native/test ownerも同じ行に置きます。parity checkはdeclared-only、defined-only、feature-unreachableを分類します。allowlistにはreason、owner、expiry、reopen conditionを要求します。これは全targetのABIの正しさを確かめるものではなく、repository横断の更新漏れを検出するGateです。

証拠の強さは件数ではなく、問いとidentityと版が一致しているかで決まります。次章では、失敗時にこの階層を入口から順に使います。

## 15. build failureを入口から順に診断する

build failureでは、最後のlinker messageから無関係なsourceを直し始めないことが重要です。Remlの構成に合わせ、最初に失敗したGateを入口から特定します。

### Gate 1: manifestとtarget

rootには通常名の`Cargo.toml`がなく、各crateは`--manifest-path`を入口にします。manifest not found、package not member、target not foundが出た場合は、working directory、manifest、package名、binary名をmetadataで確認します。package `reml-llvm-backend`、crate `reml_llvm_backend`、binary `reml_backend`はそれぞれ別の名前です。

### Gate 2: packageごとのfeature

`--features metrics`の対象は入口packageのnamespaceです。frontendとruntimeの`metrics`は別であり、現行frontendはruntime edgeに対してmetricsを常時要求します。unknown featureになる場合はspelling、hyphen/underscore alias、optional dependencyのimplicit featureを調べます。認識されてもcodeに差が出なければ`cfg(feature)`を検索します。

### Gate 3: build scriptの入口とearly return

`cargo -vv`でcustom build commandとdirectiveを観測します。execution defaultとruntime/ffi defaultのearly returnは正常です。runtime本体はCMakeまで進みます。期待と違うならcustom-build target、feature environment、rerun条件、cacheを確認します。

### Gate 4: external tool

`llvm-config`、CMake、Ninja、clang、archive tool、PCRE2、vcpkg、toolchain fileの起動・version・targetを確認します。toolがPATHにあることと、要求version・architectureへ適合することは別です。ORCはLLVM 19.1以上の19系を要求します。

### Gate 5: native artifact

runtimeは`OUT_DIR/native-build`のarchiveを明示的に確認します。ORCはC native archiveとRust dynamic runtimeをassertします。runtime/ffiはsource tree側の`native/build`を事前にassertしないため、欠損の検出がfinal linkまで遅れ得ます。同名fileでも生成場所、profile、target、featureを区別します。

### Gate 6: final linker

undefined symbolでは参照元object、定義候補、archive member、link order、visibility、name mangling、platform prefixを確認します。archiveに定義があってもmemberが抽出されなければ解決しません。whole archive/force-loadはpruningを防ぎますが、重複symbolも顕在化させます。

現行ORC filterが除外するのは`parse_stub`です。ABI正本がRust dynamic runtimeにあるため、C stubをforce-loadしません。基準稿にあった`source_metadata`除外は現行sourceにはないため、古い原因分析へ戻さないよう注意します。

### Gate 7: dynamic loaderとself-check

link後もdylib、so、DLLやPCRE2が探索pathにないと起動できません。rpath、PATH系の環境変数、copy先、architectureを確認します。ORC scriptにはcopy errorを捨てる箇所があるため、fileの存在を直接観測します。

self-checkではexit code、stdout、stderr、artifactの有無を一緒に記録します。feature無効の125、ABI/schema mismatch、program自身のexitを、同じ整数値の意味へ潰して扱いません。

```mermaid
flowchart TD
    M["1 manifest/target"] --> F["2 feature resolution"]
    F --> B["3 build.rs/early return"]
    B --> T["4 external tool"]
    T --> A["5 native artifact"]
    A --> L["6 final link"]
    L --> D["7 loader/self-check"]
```

既知のFiber failureがあったからといって、すべてのruntime failureを同じ原因と見なしません。CMake configure、archive欠損、別symbol、loader failureはそれぞれ別です。逆に、過去にgreenでも、現在のcommit、feature、target、environmentへ外挿しません。

この順序は一般的な「簡単なものから試す」ではありません。Remlの独立manifest、三つのbuild script、二つのnative生成場所、ORC self-checkに対応した診断順です。各Gateのowner fileと観測面を結ぶことで、修正範囲を狭めます。

## 16. 変更シナリオで依存境界を使う

構成を理解したかは、変更時に同時修正箇所と証拠を予測できるかで確かめられます。fileを置く場所だけでなく、宣言、解決、artifact、validation、consumer、test、traceを一組として考えます。

### 新しいcompiler crateを追加する

まずownerと入出力を決めます。frontend内部型をborrowするのか、shared MIRを読むのか、別schemaを持つのかでgraph上の位置が変わります。新しいdirectoryとmanifestを置いただけでは、各manifest-path command、CI、script、inventory、配布toolchainへ自動的には参加しません。

contractsへ依存するなら、新crate固有のstateを共有crateへ押し込みません。producer→新crate→consumerの成功traceだけでなく、古いschemaやfuture schemaの拒否、failure時に後段artifactを公開しないことも確認します。package追加はbuild graph、contract graph、evidence graphの追加です。

### contractsへfieldまたはvariantを追加する

optional fieldへserde defaultを付けても、意味上安全とは限りません。security/capabilityを空にした結果が安全な拒否になるか、検査の迂回になるかを決めます。enum variantはdecodeとexhaustive matchへ影響します。producerがemitする前にconsumerを更新するか、schemaを上げてold consumerがpreflightで拒否するようにします。

roundtripだけでなくnegative validationを追加し、frontend、backend、interpreter、executionのconsumerを検索します。package versionと個別contract versionのどちらを変えるかもdecisionとして残します。

共有crateには拡張境界もあります。DSL export、conductor plan、embedding mapなどはversion付きcontractとして扱い、artifact identity、integrity、signature trustを別状態にします。保存pathをdigestへ混ぜず、署名検査だけがkey ID、trust、失効、期限を要求します。

### Cargo featureを再編する

compile-time包含、dependency選択、runtime policy、API stabilityのどれに当たるかを最初に決めます。source capabilityならCargo featureではなくcontracts/runtime policyがownerかもしれません。Cargo featureはadditiveに組み合わせられるかを確認します。

sourceの`cfg(feature)`、build scriptの`CARGO_FEATURE_*`、`required-features` target、CI、docs、aliasを検索します。default/no-default/個別/bundleのmatrixをcompileし、external tool/linkを伴うlaneはself-checkまで確認します。feature renameではhyphenとunderscoreの正規化、canonical名、alias削除時期を記録します。

### 新しいtargetまたはhostを追加する

Cargo target、Rust triple、host、CanonicalTarget、ExecutionTargetContract、profile capabilityを分けて設計します。既存enumへvariantを1つ加えるだけでは、cross product validationに拒否されます。success combinationとunsupported combinationをtestし、nativeへのsilent fallbackがないことも確認します。

native platformならC compiler、toolchain file、archive suffix、PCRE2、export flagを調べます。system library、ORC branch、rpath、dynamic library名も対象です。hostとtargetが異なるtestを用意し、`cfg!(target_os)`と`TARGET`の混在を監査します。実hostがなければ、証拠範囲がcompile-only/validation-onlyであることを明記します。

### native sourceまたはsymbolを追加する

CMakeListsのsource、header declaration、Rust extern/exportを追います。contracts symbol table、backend/interpreter route、rerun path、visibilityも対象です。archiveへobjectが入ることと、final binaryへmemberが保持されることは別です。`nm`や`llvm-nm`でdefined/undefinedを観測し、link順序とABI smoke testを確認します。

ABI inventoryにはcalling convention、parameter/result、allocator/destructor、nullability、transfer、ownerを追加します。whole archiveが必要なら、通常抽出で保持されない理由と重複回避の方法を説明します。linkがgreenでもlayoutやownershipが違えばruntime corruptionになるため、呼出しtraceが必要です。

### 生成contextと公開transactionを変更する

`ffi_bindgen`の入力はheader textだけではありません。選んだ`compile_commands.json` entryのinclude、define、language standardを正規化し、headerと一緒にinput hashへ含めます。同じheaderでもcompile contextが違えば別の生成単位です。

native artifactの公開も単なるrenameではありません。destination lock、ランダムworkspace、complete marker、sync、旧版backup、新版rename、parent syncというtransactionで扱います。processがexit 0で終了するだけでなく、complete markerを持って公開されたdirectoryが成功artifactです。変更時はcrash途中の未完成directoryをconsumerが読まないことをtestします。

### builderやhandleの出口を変更する

builderが`Manifest`を返すなら、その出口がvalidationを迂回しないか確認します。現行の`ManifestBuilder::finish`は`ManifestDiagnosticResult<Manifest>`を返し、成功値を渡す前に`validate_manifest`を通します。negative testでは正常値を構築してから対象fieldだけに故障を注入し、production constructionとの違いを明示します。

opaque handleもlayoutだけが契約ではありません。生成thread、利用可能なentrypoint、dispose ownerまでが契約に含まれます。embedding contextはthread affinityを記録し、load/run/error/disposeで検査します。型のownerだけでなく、validityとlifetimeを確定する境界を追います。

### workspace統合またはcontracts分割

workspace統合はcommandの簡素化とcache共有をもたらしますが、feature unification、resolver、profile、lockfile、OUT_DIR layoutを変えます。executionのruntime target推測、runtime/ffiの固定path、Windows copyのancestor仮定、script/reportのartifact pathを監査します。個別の `--manifest-path` を使う手順も維持します。

contracts分割は無関係なrebuildとversion couplingを減らせます。一方、ID、target vocabulary、dependency cycle、re-export互換が課題です。module行数ではなくconsumer matrixとcontract lifecycleで判断します。下位primitive/ID crateが上位protocolへ依存しないDAGを保ちます。

どの変更でも、成功形だけでなく拒否、未完成artifact、version mismatch、availability不足を証拠へ含めます。V02の地図はdirectory案内ではなく、同時に更新すべきGateを選ぶための地図です。

## 17. 現構成のtrade-offを評価する

固定実装を説明するとき、現状を必然や理想として扱いません。Remlの独立manifest、中央contracts、軽量syntax、build script統合には利点と費用があります。

| 境界 | 利点 | 費用・監査点 |
| --- | --- | --- |
| 独立manifest | contracts/syntaxをnative buildから切り離して限定testできる | 横断command、lockfile、feature matrix、cache管理が分散する |
| 中央contracts | ID、schema、target、diagnosticのdriftを防ぐ | 25 moduleが同じpackage/rebuild単位になり得る |
| syntax DTO | IDE/architecture consumerをfrontend ASTから切り離す | adapterでvariant/spanを落とす可能性がある |
| Cargo feature | 重いlaneをdefaultから外せる | CIで選ばれないlaneのbit rot、空featureの見えにくい副作用 |
| runtime build.rs | CargoからCMake archiveを一貫生成できる | frontend closureにもnative toolchain/PCRE2が入る |
| runtime/ffi build.rs | 既存archive再利用でbuildを短くできる | source tree artifactのstale/cross-target混在 |
| execution build.rs | 複雑なORC linkとABI filterを一か所へ集約できる | host/target混在、flag parsing、copy error、外部前提が集中する |

個別のcontract versionは意味互換を切り分けますが、Cargo package releaseがそれを正しく運ぶ必要があります。route projectionは実装と証拠のdriftを検出しますが、evidenceの内容そのものを自動的に真にするわけではありません。transactional publishは未完成artifactを閉じますが、lockとrecoveryの運用costを伴います。

改善候補を本文のついでに実装変更へ混ぜません。owner、再現、risk、受理条件を持つ別flowで評価します。解説書の役割は、現行経路と限界を正確に示し、変更者がtrade-offを再評価できる材料を残すことです。

## 18. 読解のチェックポイント

次の問いに、directory名だけでなくmanifest、symbol、Gateを使って答えてみてください。

1. monorepo全体が一つのCargo workspaceではない根拠は何でしょうか。
2. package、library crate、binary target、artifactはどう違うでしょうか。
3. `reml-llvm-backend`と`reml_llvm_backend`はそれぞれどの名前でしょうか。
4. contractsへconsumer実装型を置かない理由は何でしょうか。
5. package versionとMIR schema versionを分ける理由は何でしょうか。
6. contractsの`src/build.rs`とruntimeのroot `build.rs`は何が違うでしょうか。
7. syntaxはどのDTO/adapterでfrontend ASTへの依存を避けているでしょうか。
8. Parsed、Partial、Failed、Heuristicを誰が生成するでしょうか。
9. 同名の`metrics` featureがpackageごとに別である理由は何でしょうか。
10. Cargo `orc-jit`、engine capability、program requirementは何が違うでしょうか。
11. Cargo target、Rust triple、host、CanonicalTarget、execution contractの例を挙げられるでしょうか。
12. executionのdefaultでLLVM処理へ進まない分岐はどこでしょうか。
13. ORCでC archiveとRust dynamic runtimeの両方が必要なのはなぜでしょうか。
14. 現行のarchive filterが`parse_stub`を除く理由は何でしょうか。
15. runtimeとruntime/ffiは、archiveを誰がどこへ作ると仮定しているでしょうか。
16. CMake成功後のundefined symbolはどのGateでしょうか。
17. metadata、unit test、link log、self-checkは何を証明しないでしょうか。
18. 新target、新symbol、新contract fieldで同時に更新するGateは何でしょうか。

repositoryを開いて、次のread-only exerciseを行えます。

- 11のmanifestのmetadataからpackage、workspace root、local edge、custom build、auto targetを表にします。
- contractsのpublic moduleを役割群へ分類し、各consumer edgeを一つ追います。
- runtimeの`numeric`とruntime/ffiの`runtime_support`で、Cargo closureと外部副作用を別欄にします。
- execution build.rsでearly return後のcommand、file check、copy、link directiveを分類します。
- 三本のbuild scriptについて、host macOS・target Linuxを仮定した調査項目を書きます。
- contractsのtest名を局所validation、projection、consumer integrationへ分類します。
- ORC self-checkのexit、stdout、stderr、artifactを観測し、feature無効とtoolchain failureを分けます。
- ABI inventoryの一つのsymbolについて、header、Rust、native、test、ownershipを結びつけます。

exerciseで実装変更は不要です。最初にdependencyとartifactをread-onlyで解決し、推測と確認済みを分けます。feature付きnative buildを試す場合は、外部前提、生成場所、cleanupを先に確認します。

## 19. まとめと次の分冊への橋

Remlは一つのGit repositoryですが、compiler配下の11 packageは各manifest-pathを入口にします。package、crate、Cargo target、artifactを分けると、library、binary、test、bench、custom buildの責任を追えます。Cargo dependencyと、MIR、subprocess、native archive、dynamic runtimeの値・artifact flowも別です。

contractsは25 moduleの共有物置ではありません。schema、ID、target、diagnostic、stdlib/Wasm surface、measurement、promotion、route evidenceを実装型から独立させる支点です。syntaxもDTOとadapterによりfrontend ASTを所有せず、indexの確度とarchitecture policyを共有します。

Cargo featureはbuild graphの入力であり、runtime capabilityやAPI stabilityではありません。emptyな`orc-jit`も、選択後はLLVM、C++、C archive、Rust dynamic runtime、platform linkerを必要とします。targetもCargo生成単位、Rust triple、host、CanonicalTarget、execution contractへ分けます。

三本のbuild scriptは同じnative runtimeへ接続しても責任が違います。executionはORC bridgeと複数artifactを組み合わせ、runtimeはCMakeで`OUT_DIR`へarchiveを作り、runtime/ffiはsource tree側の既存archiveを選びます。生成owner、path、feature gate、failure stageを同一視しません。

testとmetadataには射程があります。contracts 76、syntax 11という現行testは局所契約を示します。metadataはCargoの解釈、link logはexternal link、self-checkはavailability、traceは実行結果を示します。件数や下位証拠を、未実行のplatformやfeature laneへ拡張しません。

次のV03ではsource、span、token、lexerへ戻ります。V02の地図により、lexerがfrontend内の変換責任を担い、Cargo featureやnative buildとは別の層にあると分かります。byte offset、token分類、scanner stateを追うときも、owner、入力、出力、失敗、consumer、証拠という同じ読み方を使います。
