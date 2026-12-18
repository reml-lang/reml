# Reml コンパイラ・ソースコード完全解説 V10

> **2026-09-21 current差分:** MIR interpreterのtyped execution graphだけがsupportedである。AOT/JIT/Wasm/nativeは効果発生前に `execution.engine.unsupported` を返す。旧専用planの対応表は現行能力として読まない。

## 実行を「起動」ではなく「契約の完遂」として読む

コンパイラが機械語を生成したところで、利用者の仕事は終わりません。生成物を実行可能な形に組み立て、適切なtargetで起動し、権限を必要最小限に制限し、時間やメモリを使い切ったプログラムを停止し、成功と失敗を機械可読な結果へ戻す必要があります。Remlでこの責務を引き受けるのが`compiler/execution` crateです。

このcrateを「できあがったbinaryを`Command`で起動する薄いwrapper」と考えると、ソースの大半を読み違えます。実際には、同じReml sourceをMIR interpreter、native AOT、LLVM `lli`、in-processまたは隔離processのORC、Core WebAssembly、Component Model、WASI commandという性質の違う実行系へ接続します。その差を吸収しながら、互換性、feature、target、capability、resource、cache、diagnosticを一貫した契約へまとめます。ここでの中心問題は「どう起動するか」だけではありません。「起動してよいか」「何を生成したか」「どの段階で止まったか」「失敗を誰の責任として分類するか」を決めることです。

本巻では`ExecutionRequest`が各engineへ分岐し、最後に`ExecutionOutcome`へ収束する道筋を読みます。V08で見た共有MIRは実行系への入力契約であり、V09で見たinterpreterは一つのengineです。本巻はその外側、つまりsourceをMIRへ変換するfrontend process、artifactを作るbackend/toolchain、子processの監督、cacheの公開、Wasm hostのresource controlまでを扱います。LLVM IRそのものを生成するbackend内部は次巻の主題です。

この図の上半分は、実行の前に失敗することを積極的に認めています。たとえば`wasm32-wasip2`の要求をnative AOTへ流し、たまたまhostで動くbinaryを作ることは「便利なfallback」ではありません。target contractを破る別のプログラムを実行したことになります。Remlのexecution層は、そのような曖昧な成功よりも安定した拒否を選びます。

### 本巻で使う小さなプログラム

説明では、概念を具体化するため次のようなsourceを想定します。

```reml
fn main() -> Int {
  40 + 2
}
```

このsourceがnative AOTなら`module.mir.json`、`module.ll`、`module.o`、`program`へ変わり、Core Wasmなら`module.wasm`へ変わります。Component laneではさらに`module.component.wasm`とmanifestが加わります。重要なのは、同じsourceでも単に拡張子が違うのではなく、公開entry、import、host capability、resource modelが違うことです。

### 読み進めるときの四つの軸

第一の軸は**表現**です。source、MIR、LLVM IR、object、native executable、Core module、Componentのどの段階にいるかを常に確認します。第二は**owner**です。一時directory、cache entry、child process、ORC session、Wasmtime `Store`を誰が作り、誰が破棄するかを見ます。第三は**policy**です。target、profile、capability、featureのどれが経路を許可するかを見ます。第四は**観測**です。stdout/stderr、diagnostic、audit、timing、artifact、cache statusのどこへ結果が記録されるかを見ます。この四軸を保てば、11,000行を超えるcrateでも責務を見失いません。

<a id="execution-common-outcome"></a>

## 1　異なるengineを一つの結果へ収束させる

### 1.1 orchestratorとは何か

orchestratorは、複数の処理を順番に呼ぶだけの関数ではありません。各処理の前提条件を検査し、所有するresourceのlifecycleを管理し、途中失敗を共通の語彙へ翻訳する層です。Remlでは`compiler/execution/src/lib.rs`がこの共通部を所有し、`compile_run.rs`、`lli.rs`、`mir_run.rs`、`orc.rs`などがengine固有のadapterとなります。

厳密には、orchestrationの入力は「実行してほしい」という曖昧な命令ではなく`reml_contracts::execution::ExecutionRequest`です。そこにはengine、profile、target、MIR path、引数、環境、capability、required feature、timeoutがあります。出力は`ExecutionOutcome`で、終了分類、exit status、signal、標準出力、標準エラー、diagnostic、audit、stage timing、artifact directory、cache key/statusを保持します。

ここでrequestとoutcomeが`contracts` crateにあることが重要です。execution crate内部だけのenumなら、CLIや外部toolが同じJSONを安定して解釈できません。共有contractに置くことで、実行engineを交換しても境界の語彙は変わりません。一方、`AotCommand`や`AotLanePlan`はexecution実装の組み立て詳細なので`lib.rs`にあります。この配置は「wireで共有する意味」と「crate内部の手順」を分ける依存方向になっています。

### 1.2 `ExecutionOutcome`は成功値ではなく終端記録である

`ExecutionOutcome`という名前から、成功した実行だけを返す型だと思ってはいけません。これは試行がどの終端へ達したかを記録します。主要な`ExecutionTerminationKind`は`Rejected`、`InternalFailure`、`TimedOut`、`Signaled`、`Exited`です。

- `Rejected`は、sourceを実行する前にrequestやpolicyが不適合だったことを表す。
- `InternalFailure`はcompiler stageの非zero終了、tool起動失敗、JIT materialization失敗など、プログラムの通常exitとして扱えない失敗である。
- `TimedOut`は時間制約が発火し、子processやWasmtime実行を停止した終端である。
- `Signaled`はUnix signalなどによりprocessが終了し、通常のexit codeでは表せないことを示す。
- `Exited`はprocessが通常のexit statusを返したことを表す。`exit_status == Some(0)`とは限らない。

最後の区別は実務上とても大切です。利用者のRemlプログラムが明示的に`7`で終了した場合、compilerが壊れたわけではありません。`termination=Exited, exit_status=Some(7)`とすれば、test runnerやCLIは「program failure」と「compiler infrastructure failure」を別々に扱えます。

```mermaid
flowchart TD
  X["execution attempt"] --> Q{"programを起動したか"}; Q -->|no: policy| R["Rejected"]
  Q -->|no: tool/compiler| I["InternalFailure"]; Q -->|yes| Z{"終了理由"}
  Z -->|deadline| T["TimedOut"]; Z -->|signal| S["Signaled"]
  Z -->|normal status| E["Exited: 0も非0も含む"]
```

`diagnostics`と`stderr`も同じものではありません。stderrは子processが出したbyte列をlossy UTF-8へ投影した観測値です。diagnosticは`code`、`message`、`stage`、`details`を持つ安定した分類です。利用者向け表示ではstderrが有用でも、CIが分岐するならstable codeを使うべきです。たとえばAOT frontend失敗は`execution.aot.frontend_failed`、target不一致は`execution.target.not_host`のように分類されます。

`audit`は診断とは別に、何が起きたかの肯定的な履歴をJSON valueとして残します。`execution.started`、`execution.stage_completed`、`execution.completed`、`execution.cache_published`などです。`timings`はstage名とelapsed nanosecondsの組で、performance測定にも失敗位置の理解にも使えます。これらを一つのmessage stringへ詰め込まず別fieldにしたため、人間向け表示、監査、profilingを独立に進化させられます。

<!-- walkthrough -->

### 1.3 walkthrough 1: compatibility mismatchは一段も起動しない

`run_aot_lane_mode`の最初のbranchを読みます。

```rust
if let Err(error) = plan.request.compatibility.validate_against(expected) {
    return rejected(
        plan,
        expected,
        error.code(),
        "execution compatibility mismatch",
    );
}
```

入力は、requestに埋め込まれたschema/runtime ABI/compiler version等のcompatibilityと、runnerが期待するcompatibilityです。`validate_against`が失敗すると、stage順序の検査すらせず`Rejected`を返します。したがって、古いclientが新しいrunnerへ未知のcontractを渡したとき、frontendを一度起動してから失敗することはありません。副作用の前に互換性を確定する順序が不変条件です。

unit test `version不一致時は一段も実行しない`は、失敗するcommandを用意するだけでなく、stageが起動されなかったことを観測します。このtestが保証するのはAOT共通laneの順序であって、すべてのdedicated binaryが外部JSONを同じ順でdecodeすることまでは保証しません。

<!-- walkthrough -->

### 1.4 walkthrough 2: engine identityを早期に固定する

続くbranchは`plan.request.engine != ExecutionEngineId::Aot`を拒否します。AOT用のstage列へ`LlvmJit` requestが渡されたときに、内部手順が実行できそうだからといって受理する設計にはしていません。engine IDは単なる表示labelではなく、capability requirement、cache semantics、termination分類を選ぶ契約の一部です。

```rust
if plan.request.engine != ExecutionEngineId::Aot {
    return rejected(
        plan,
        expected,
        "execution.aot.engine_required",
        "AOT lane requires engine=aot",
    );
}
```

反例は、`engine=mir`なのにAOT executableを起動し、outcomeだけ`engine=mir`と書く実装です。それではdebug traceやresource budgetがMIR semanticsだと信じたconsumerを欺きます。Remlは要求されたengineと実際のlaneを一致させます。

### 1.5 policy gateの順序

`validate_execution_policy`は、target contract、host target、profile/capability、required featureを検査します。この関数の返り値が`Result<(), ExecutionDiagnostic>`であることに注目したいです。単なるbooleanでは、どのgateがなぜ拒否したかを安定して返せません。

```rust
pub(crate) fn validate_execution_policy(
    request: &ExecutionRequest,
) -> Result<(), ExecutionDiagnostic> {
    if let Some(target_contract) = &request.target_contract {
        if let Err(code) = target_contract.validate() { /* diagnostic */ }
        if request.target != target_contract.canonical_target { /* reject */ }
        if target_contract.architecture == ExecutionTargetArchitecture::Wasm32 {
            /* native pipelineへ流さない */
        }
    }
    // host、profile/capability、featureへ続く
}
```

target contractはtarget名のstringより強い型付き契約です。architecture、entry model、host profileなどの組合せに不正がないか`validate()`で検査し、その`canonical_target`がrequestのtargetと一致することを確かめます。さらにarchitectureがWasm32なら、このnative共通policyから`execution.target.pipeline_unavailable`を返します。これはWasmを実行できないという意味ではなく、「target-aware artifact pipelineを使え」というrouting上の拒否です。

host targetの判定では`native`を許し、それ以外はtarget stringに現在の`ARCH`と`OS`が含まれるかで判断します。これは完全なtarget triple parserではなく保守的な局所判定です。macOSなら`macos`または`apple-darwin`、Windowsなら`windows`または`pc-windows`を認識します。新しいtriple表現を追加するときは、この関数だけでなくtyped target contract/resolverも揃えて直す必要があります。

<!-- walkthrough -->

### 1.6 walkthrough 3: deterministic profileはnative authorityを拒否する

requestのcapabilitiesに`native`、`ffi`、`dynamic_library`のいずれかがあり、profileが`Deterministic`または`Const`なら`execution.capability.denied`になります。ここでcapabilityは「コードにその命令が現れた」という検出結果ではなく、実行に付与しようとするauthorityの宣言です。

決定論的profileとは、同じ明示入力から同じ観測結果を得ることを目標に、ambientな外界依存を制限する実行modeです。native libraryを自由に呼べば、制限を迂回して時刻、filesystem、process-global stateへ到達できるため、その保証が崩れます。`Const`はさらに`jit` capabilityも拒否します。JIT compilationが必ず非決定的という意味ではなく、compile-time evaluationの小さな信頼境界へnative code generationを持ち込まないpolicyです。

unit test `cross_targetとdeterministic_nativeを実行前に拒否する`は二つの別条件を扱います。これを「deterministicなら何も実行できない」と一般化してはいけません。MIR interpreterは明示capabilityを制限しながら純粋な計算を実行できます。

<!-- walkthrough -->

### 1.7 walkthrough 4: required featureはengineごとに解釈する

最後に`validate_execution_feature_requirements(request.engine, &request.required_features)`を呼びます。required featureはCargo featureそのものではなく、execution contractが要求する機能の宣言です。engineによって実現できるfeatureが違うため、同じ一覧でも判定が変わり得ます。失敗は`feature_preflight` stageのdiagnosticになり、error型が生成したdetailsも保存されます。

この順序には一つの設計上の含意があります。target/profileが明らかに不正ならfeature調査まで進みません。利用者には最初の確定的な違反を返し、複数の推測的エラーを一度に並べません。一方で静的検査toolが全違反を収集したい場合、このfail-fast関数をそのまま流用するのではなく別のcollectorが必要になります。

### 現行補足――RPB4I追補: trait featureとengine availabilityを分ける {#rpb4i-v10-trait-engine-boundary}

trait dispatchの公開fixtureがMIR interpreterで42を返しても、orchestratorはAOT/JITまで成功したと報告しません。同じsource、同じfeature oracleでも、engine選択後のtoolchain availabilityとbackend capabilityは別gateです。今回の環境ではMIRをsupported、AOTを`execution.aot.toolchain_unavailable`、JITを`execution.jit.orc_unavailable`として観測しました。

この分類はtrait lowering failureをengine unavailableへ丸めるためではありません。frontend checkと共有MIR生成が成功した後、どのengine boundaryで停止したかを保存します。将来AOT/JITを昇格するときは、単なる起動成功ではなくV04-E005/E006/E008/E010〜E012の同じ終了値を再利用し、cache keyにもdictionary ABIやcompiler revisionの変更が反映されることを確認します。

### 現行補足――RFESH追補: handler differentialでunavailableをpassにしない {#rfesh-v10-engines}

RFESHのnested handlerはAOTとMIRでdeterministic exit 0になりました。一方LLVM JITは`lli`がなく`execution.jit.lli_unavailable`です。orchestratorはこの三結果を一つの成功率へ潰さず、engine、availability、artifact、exit、diagnostic codeを別fieldで保存します。historicalな99/99 matrixもcurrent tool availabilityの代用にしません。

walkthroughでは同じfixture hashをAOT/MIR/JITへ渡し、AOTとMIRのsemantic oracle一致、JITのunavailable分類を確認します。frontend errorやMIR validation errorをengine unavailableへ再分類してはなりません。索引はengine selection、availability probe、outcome JSON、artifact publication、differential comparatorです。

### 現行補足――2026-08-24 RTUCEH追補――availability projectionとV07公開経路 {#rtuceh-v10-text-availability}

prelinkはcanonical manifestのidentityとMIR interpreterのavailabilityを照合し、V07-B001〜B012の全named operationを受理します。test reportは12件すべてで`main_executed=true`、operation count>0、exit 0を記録します。操作名をallowlistへ追加しただけでは合格にせず、同一sourceのcheck、test、run、値oracleを必要とします。

typed contractとavailabilityの差はdrift checkerがcurrent 17、planned 3、allowlist 1、fixture 12として追跡します。MIR対応をAOT、JIT、Wasmのcapabilityへ外挿せず、別engineは独立したavailabilityとsemantic oracleを持ちます。

<!-- rfcpeh-current-edition-20260824 -->

### 現行補足――RACPEH現行版追補: engine routeと非同期outcome

<!-- book-anchor:racpeh-v10-async-execution-outcome -->

`reml test --engine mir --report json`はsource checkとmain実行を分け、RACPEHの7教材で`main_executed=true`、exit 0、diagnostics空、操作数5/7/7/10/5/17/22を固定します。spawn/joinはtask ID、scopeはscope ID、timeout/cancelはreason、各eventはpending countを必要に応じて持ちます。

route判定はoperation、engine、target、profile、capabilityの積です。MIR portable dev/releaseのsupportedを、native hostのnarrow/fail-closed、LLVM/AOT/JIT/Wasmの未選定へ外挿しません。preflightが名前を認識したことと、値・callback・cleanupまで意味実行したことも分けます。

### 現行補足――RNDPECH追補: companion availabilityによるpreflight

RNDPECHの52行matrixは26 operationについてMIR/native両側を持ちます。public CLIはURL/JSON/schema/migrationのsupported行を完遂し、HTTP/socketのunsupported行はoperation path付き診断で停止します。orchestratorは、runtime ownerが存在するからといってMIR fallbackやnative成功を装いません。

book validatorも同じ境界を使い、runnable fixtureと`run-fail` fixtureを別分類で実行します。engine、target、feature、capability、証拠日を一行へ結び付け、古いbinaryやcheck-only成功をcurrent executionへ昇格させません。

### 現行補足――RPPETH追補: parser engine差を同一sourceで分類する {#rppeth-v10-parser-engine-matrix}

V12-E004は通常MIRでcheck・test・runを完遂します。同じsourceをnative AOTへ渡すと`make_service`のrecord literalを`backend.mir.literal.invalid`で拒否し、wasm AOTも同じbackend原因で停止します。LLVM ORC JITは現行buildで`execution.jit.orc_unavailable`です。

orchestratorはこの差をfallbackで隠さず、engine、target、failure stageを保存します。MIR supported、AOT unsupported、ORC unavailableは別classificationであり、型検査成功またはfixed CST laneを他engineの成功へ昇格させません。

### 現行補足――RIECH現行版追補

orchestration層はengine、target、artifact、entry、hostを分離し、request/source/artifact/profile/grant identityをoutcome v2へ接続します。WASIのdeclared/actual/effective三集合、bounded resource、Component/browser multi-host evidence、local promotion judgmentを同じprovenance chainで追跡します。

## 2　子processをresourceとして監督する

### 2.1 `command_output`が隠している難しさ

Rustの`Command::output()`なら数行でprocessを起動できます。しかしexecution層には、明示環境、stdin継承、stdout/stderrの同時回収、timeout、signal転送、process group終了が必要です。`lib.rs::command_output`はこれらを一か所へ集めます。

```rust
let mut command = Command::new(program);
command
    .args(args)
    .stdin(Stdio::inherit())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
if let Some((environment, inherit)) = environment {
    if !inherit {
        command.env_clear();
    }
    command.envs(environment);
}
```

environmentが`Some`のときだけ実行program用の環境policyを適用します。`inherit=false`なら`env_clear()`してから明示mapを追加します。compiler stageでは`None`を渡す箇所があり、toolchain探索に必要な通常環境を継承します。一方、生成された利用者programやJIT executorにはrequestのenvironment policyを適用します。この差を無視してすべて`env_clear`するとcompiler自体が`PATH`やSDKを見つけられず、逆にすべて継承するとdeterministic/secure profileへsecretやambient configurationが流れます。

### 2.2 pipe deadlockを二本のreader threadで避ける

子processのstdoutとstderrは両方pipeです。一方だけを最後まで読んでから他方を読むと、他方のOS pipe bufferが満杯になり、子processが書込み待ち、親は一方のEOF待ちというdeadlockになり得ます。Remlは二本のthreadを起こし、それぞれ`read_to_end`します。

```rust
let stdout_reader = thread::spawn(move || {
    let mut bytes = Vec::new();
    let mut reader = stdout;
    let _ = reader.read_to_end(&mut bytes);
    bytes
});
let stderr_reader = thread::spawn(move || {
    let mut bytes = Vec::new();
    let mut reader = stderr;
    let _ = reader.read_to_end(&mut bytes);
    bytes
});
```

reader errorを空/部分bytesとして扱い、process statusの取得を優先するtrade-offも見えます。完全なI/O error診断が必要ならthreadの返り値を`io::Result<Vec<u8>>`に変え、outcomeへ別diagnosticを投影する変更が必要になります。

<!-- walkthrough -->

### 2.3 walkthrough 5: timeoutまで5ms刻みで待つ

deadlineは`Instant::now() + Duration::from_millis(value)`で作ります。loopでは`try_wait()`を先に呼ぶため、deadline直前に終了したprocessを不必要にkillしにくいです。まだ終了せずdeadlineを越えたら`terminate_child`し、その後`wait()`してzombieを回収します。最後にreader threadをjoinします。

```rust
let (status, timed_out) = loop {
    if let Some(status) = child.try_wait()? {
        break (status, false);
    }
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        terminate_child(&mut child, forward_signals)?;
        break (child.wait()?, true);
    }
    thread::sleep(Duration::from_millis(5));
};
```

この実装はhard real-time schedulerではありません。5msはpoll間隔であり、厳密な最大超過時間を保証しません。OS schedulingやkill/waitにも時間がかかります。outcomeの`TimedOut`は「deadlineが観測され停止処理を行った」という分類であって、指定millisecondぴったりに停止した証明ではありません。

### 2.4 Unix process groupとsignal forwarding

生成programがさらに子processを作る場合、親だけをkillしても孫が残ります。Unixでは`configure_process_group`が`command.process_group(0)`を設定し、起動したchildを新しいgroup leaderにします。timeout時は負のpidを指定して`kill`し、group全体を対象にします。

さらにReml runner自身がSIGINTまたはSIGTERMを受けたとき、`SignalForwardGuard`はそのsignalを現在のchild groupへ転送します。process-wide handlerを一時的に差し替えるため、`ACTIVE_CHILD_PROCESS_GROUP: AtomicI32`にgroup IDを置きます。handler内ではheap allocationやlockを避け、atomic loadとasync-signal-safeな`kill`だけを呼びます。

```rust
extern "C" fn forward_signal(signal_number: i32) {
    let group = ACTIVE_CHILD_PROCESS_GROUP.load(Ordering::Relaxed);
    if group > 0 {
        unsafe { kill(-group, signal_number); }
    }
}
```

unsafeのpreconditionは、負の値として渡すIDが専用process group leaderであること、handler内で呼ぶ関数がsignal-safeであること、保存した旧handlerを同じsignalへ戻すことです。`Drop`はactive groupを0にしてから旧handlerを復元します。ここでRAII、つまりresource acquisition is initializationとは、guardの存在期間とprocess-wide設定の有効期間を一致させる設計です。正常returnだけでなくearly returnやpanic unwindでも`Drop`が走ります。

ただしglobal atomicは同時に二つのforwarding executionを走らせる設計ではありません。後からinstallしたchildがIDを上書きします。現行CLIが一度に一つのprogramを監督する前提には適合しますが、libraryとしてparallel executionを追加するならprocess-wide signal routerを再設計しなければなりません。これはソースから導ける制約であり、testでparallel safetyが保証されているわけではありません。

<!-- walkthrough -->

### 2.5 walkthrough 6: programの非zero終了をcompiler失敗から分ける

AOT stage loopではfrontend/backend/object/linkの非zero終了を`InternalFailure`にします。全stage成功後のprogram executionでは、status codeが7でも`Exited`でdiagnosticなしになり得ます。unit test `programの非zero終了をcompiler失敗と区別する`はこの境界を固定します。

入力が「compiler commandはすべて0、program commandだけ7」なら、timingsには4つのcompile stageとexecuteが並び、auditには各`stage_completed`と`execution.completed`が残ります。`exit_status=Some(7)`を受け取った上位CLI/test runnerが利用者programの失敗として表示します。もしprogram stderrにpanic signatureがあって特別な診断へ分類するengineなら、ORC側の`classify_program_stderr`のような追加層が必要です。共通AOT laneはstderr文字列だけでprogramの意味論を推測しません。

<!-- walkthrough -->

### 2.6 walkthrough 7: signalとexit codeは同じ整数ではない

Unixの`ExitStatusExt::signal()`を`exit_signal`が読みます。signal終了なら`termination=Signaled`、`signal=Some(n)`、`exit_status`は通常`None`です。shellが`128 + signal`のようなcodeを表示することがあっても、それはshellのprojectionでありOS statusの本来の二分類ではありません。Reml outcomeはsignal fieldを別に保ちます。

Windows/non-Unix版`exit_signal`は常に`None`であり、process group/signal guardもno-opです。そのため同一APIでもplatformごとの観測能力が違います。文書やconsumerは「全platformでsignal numberが得られる」と主張してはいけません。

<a id="execution-aot-cache"></a>

## 3　AOTを四段のartifact変換として読む

### 3.1 AOTの意味

AOTはahead-of-time compilation、すなわちprogramを起動する前にnative artifactまでcompileする方式です。JITが実行時にmachine codeをmaterializeするのに対し、Remlの正準AOT laneは`frontend → backend → llvm_object → link`を先に完了し、その後にだけexecutableを起動します。

`AOT_STAGE_ORDER`がslice定数として固定されています。

```rust
pub const AOT_STAGE_ORDER: &[&str] =
    &["frontend", "backend", "llvm_object", "link"];
```

これは表示順ではなく受入条件です。`AotLanePlan.stages`からstage名を集め、完全一致しなければ`execution.aot.pipeline_invalid`で拒否します。余分なstage、欠けたstage、順序入替えはすべて不正です。plugin code generationのstageを追加したいとき、呼出し側だけ配列へ挿入しても動きません。定数、failure code、timing/audit consumer、testを同時に改訂する必要があります。

### 3.2 `AotCommand`と`AotLanePlan`

`AotCommand`はstage名、program path、args、stage固有のtimeoutを持ちます。環境mapを持たない点に注意します。compiler/toolchain stageはrunner環境を使い、利用者programの環境は`ExecutionRequest`にあります。`AotLanePlan`はrequest、四つのstage、最終executable pathをまとめます。

この型はSerialize/Deserializeされるため、`reml_execution_aot` dedicated binaryへplan JSONを渡せます。しかしdeserializeできることは安全性を意味しません。任意のprogram pathを実行できるplanを信頼境界外から受け取る場合、呼出し元の認証やsandboxが必要です。現行コードのstage順検査はcommand pathのallowlistではありません。

<!-- walkthrough -->

### 3.3 walkthrough 8: stage順序を壊すと何も起動しない

`stage順序を変更するとfail_closedになる` testは、正しい四つのstageの順序を入れ替えたplanを作り、`Rejected`とstable diagnosticを確認します。fail closedとは、検査に失敗したとき危険な操作を許可する側ではなく拒否する側へ倒れる性質です。

反例は、未知stageをwarningだけ出してskipする実装です。たとえば`sign` stageをskipしたartifactをそのままpublishすれば、呼出し側が期待した署名済みartifactではなくなります。順序をcontractに含めることで、古いrunnerは新しいpipelineを「だいたい同じ」と誤実行しません。

<!-- walkthrough -->

### 3.4 walkthrough 9: frontend failureで後続を起動しない

stage loopは一件ずつ`command_output`を呼びます。成功ならtimingをpushし、auditへ`execution.stage_completed`を追加します。timeoutまたは非zero終了ならその場でoutcomeをreturnします。したがってfrontendが失敗したときbackendは起動されず、古い`module.mir.json`を誤って読む機会もありません。

failure codeは`stage_failure_code`でstage名から`execution.aot.frontend_failed`等へ写します。文字列のstage名とcode mappingが別々に存在するため、新stage追加時には両者の更新漏れが危険です。未知stageを内部failureへ畳むだけでは、stable diagnostic contractが曖昧になります。

<!-- walkthrough -->

### 3.5 walkthrough 10: build-onlyとrunを同じlaneから分ける

`run_aot_lane`は`run_aot_lane_mode(..., true)`を呼び、`run_aot_build_lane`は`false`を渡します。四つのstageまでは共通で、`execute=false`ならlink済みartifactを実行せず成功outcomeにします。この共有はbuildとrunのcompile semanticsを揃えます。

一方、build-onlyのsuccessをprogram exitと同じ意味にしてはいけません。outcomeのauditとartifact directoryを見て、何が完了したかを区別します。`compile_native_artifact`はbuild-onlyを使い、destination transactionをcommitしてからartifact directoryを返します。

### 3.6 `build_plan`で表現の流れを見る

`compile_run.rs::build_plan`はworkspace内に次のpathを割り当てます。

```text
module.mir.json  frontendの出力
module.ll        LLVM backendの出力
module.o         llcのobject出力
program          linkerのnative executable出力
```

frontendは`--output json --emit-mir <mir> <source>`、backendは`--mir <mir> --emit-llvm <llvm> --target native --opt-level <n>`、llcは`-filetype=obj <llvm> -o <object>`を受けます。link commandはbackend crateの`generate_link_command`へplatform、object、native runtime、Rust runtime、executableを渡して得ます。execution層がplatform別link flagを再発明せず、backendのruntime link contractを使う点が依存境界です。

```mermaid
flowchart LR
  SRC["main.reml"] -->|frontend| MIR["module.mir.json"]
  MIR -->|backend| LL["module.ll"]
  LL -->|llc| OBJ["module.o / .obj"]
  OBJ -->|platform linker + runtimes| EXE["program / .exe"]
  EXE -->|request args/env| OUT["status + stdout/stderr"]
```

<!-- walkthrough -->

### 3.7 walkthrough 11: toolchain pathは環境、repository、fallbackの順

`CompileRunToolchain::discover`はfrontend/backend/llc/runtimeを探します。runtime path解決は`REML_RUNTIME_NATIVE_PATH`等の環境変数、repository内candidate、backend helperのfallbackという優先順を持ちます。環境変数が設定されているのにfileでなければ、黙ってrepositoryへfallbackせずerrorにします。明示指定を無視すると、利用者が別versionを検証しているつもりでbundled artifactを使う危険があるからです。

この探索はartifactのversion互換性まで保証しません。cache fingerprintにはruntime file digest等を入れますが、最初のtoolchain discoveryでABI semanticを理解するわけではありません。実linkやcompatibility contractが後段の防線となります。

<!-- walkthrough -->

### 3.8 walkthrough 12: `compile_and_run`のworkspace所有権

最初にsourceがfileか検査します。次に`keep_artifacts`が指定されていればprofileがDebugであることを要求します。通常profileで内部MIR/LLVM/objectを残せないのは、不要なartifact露出とreproducibilityの混乱を減らすpolicyのためです。

cache miss後、Debug retainなら指定pathを`create_dir`します。すでに存在すれば失敗するため、古いartifactと新しいartifactを混ぜません。retainしないなら`tempfile::Builder::prefix("reml-run-").tempdir()`を作ります。temporary objectがscopeを抜けるとdirectoryは削除されます。planのpathはそのdirectoryをborrowして使いますが、実行が終わるまでtemporary ownerが生きています。

<!-- walkthrough -->

### 3.9 walkthrough 13: native artifactをtransactionalに置換する

`compile_native_artifact`は既存destinationへ直接書きません。parentに`.name.next-<pid>` workspaceと`.name.previous-<pid>` backupを作ります。build-only成功後、既存destinationがあればbackupへrenameし、workspaceをdestinationへrenameします。二つ目のrenameが失敗したらbackupを元へ戻そうとします。

この手順はdatabase transactionそのものではありませんが、利用者が半分だけ書かれたdestinationを見る時間を避けるfilesystem transactionです。同一filesystem内renameのatomicityを利用します。process crashで`.next`や`.previous`が残る可能性があるため、次回はstale transaction pathを検出し`build.artifact_transaction_conflict`で拒否します。自動削除せず、人間が状態を確認できる側へ倒しています。

```mermaid
flowchart TD
  B["build into .next-pid"] --> Q{"build success?"}
  Q -->|no| D["delete .next; keep destination"]
  Q -->|yes| X{"destination exists?"}
  X -->|yes| BK["rename destination → .previous-pid"]
  X -->|no| CM["rename .next → destination"]
  BK --> CM
  CM -->|success| CL["delete backup"]
  CM -->|failure| RB["restore backup"]
```

ここで保証されないものもあります。異なるfilesystemを跨ぐrename、突然の電源断後のdirectory entry durability、複数processが同じdestinationを別pidで同時更新する完全なserializationは、このコードだけでは証明されません。cacheのようなlockはnative artifact transactionにはありません。

## 4　content-addressed cacheを正しく公開する

### 4.1 content addressとfingerprint

content-addressed cacheは、成果物の場所を「いつ作ったか」や任意の名前ではなく、成果物を決める入力内容のdigestから定めます。Remlでは`CompileCacheFingerprint`をJSON serializeし、SHA-256を取ったhex stringをkeyとします。

fingerprintにはcompiler/backend/runtime version、MIR schema、runtime ABI、stdlib revision、target、CPU feature、optimization、debug、sanitizer、plugin identity、compile environment、native library identity、入力fileのrole/path/digestが入ります。source本文だけをhashするcacheではありません。

```rust
pub struct CompileCacheFingerprint {
    pub compiler_version: String,
    pub backend_version: String,
    pub runtime_version: String,
    pub mir_schema_version: String,
    pub runtime_abi_version: u32,
    pub stdlib_revision: String,
    pub target: String,
    // cpu_features, optimization, debug, sanitizer, plugin...
    pub inputs: Vec<CacheInputFile>,
}
```

同じsourceでもoptimizationやruntime ABIが変われば別keyになります。逆に、実際のcode generationに影響する値をfingerprintへ入れ忘れると、cache hit時に誤ったartifactを返します。cache correctnessはhash関数の衝突耐性だけでなく、key materialの完全性に依存します。

### 4.2 独自SHA-256実装を読む位置づけ

`cache.rs::sha256_bytes`は初期state、64個のround constant、padding、message schedule、compression loopをRustで実装しています。これは暗号protocolを新設しているのではなく、cache key用のstandard SHA-256です。`core_wasm.rs`では`sha2` crateを使う別実装もあります。二箇所に分かれた実装は将来共通helperへ統合できる候補ですが、現行の説明では両方が同じhex表現を期待するかを勝手に断定しません。

source fileは`fingerprint_file(role, path)`でreadし、path stringとdigestを記録します。pathもkeyに入るため、同じbytesを別pathへ移すとkeyが変わります。これは依存identityにlocationを含める設計で、純粋なcontent-only cacheよりhit率は下がりますが、同名や役割の曖昧さを減らします。

<!-- walkthrough -->

### 4.3 walkthrough 14: fingerprintの順序をcanonicalにする

`cache_fingerprint`はsource、dependencies、上位directoryの`reml.toml`/`reml.lock`、frontend/backend/runtime artifactを入力に追加し、`(role, path)`でsortします。compile environmentもsortします。callerがdependencyを列挙した順でkeyが変わらないようにするためです。

一方、`cpu_features`や`plugin_identities`はstructへ渡されたvectorをそのまま保持します。caller側がcanonical orderを保証していなければ、意味が同じでもkeyが異なる可能性があります。これはincorrect hitではなく余分なmissを生む方向なので安全性は保ちやすいですが、cache efficiencyの改善点になり得ます。変更時には既存key compatibilityを破ることも理解しておきます。

### 4.4 cache entryのvisibility

`CompileCache`はroot/key以下のentryを扱います。公開条件はexecutableの存在だけではありません。manifestと`.complete` markerが揃ったentryだけをlookup対象にします。compile中にprocessが落ち、executableだけ残ってもhitになりません。

```mermaid
stateDiagram-v2
  [*] --> Absent
  Absent --> Locked: acquire key lock
  Locked --> Staging: copy executable + write manifest
  Staging --> Complete: write complete marker
  Complete --> Visible: lookup accepts
  Staging --> Absent: crash/cleanup
  Complete --> Pruned: size policy
```

markerを最後に書くことがpublish pointであり、databaseでいうcommit recordに近い役割を果たします。markerがあるのにartifactが欠けている場合はcorruptionとみなし、hitにしてはいけません。

<!-- walkthrough -->

### 4.5 walkthrough 15: lockをDropで解放する

`CacheLock::acquire`はkeyごとのlock fileを`create_new(true)`で作成しようとします。すでに存在すれば短く待ち、timeoutまでretryします。`create_new`は「存在しない場合だけ作る」ため、二つのprocessが同時に成功することはありません。guardの`Drop`でlock pathを削除します。

RAIIにより、publish途中のearly returnでも通常のunwindならlockが解放されます。ただしprocess killや電源断ではDropが走らず、stale lockが残ります。現行実装のtimeoutは無限待機を防ぎますが、stale ownershipのPID検証やlease更新を行うものではありません。運用toolが安全にstale lockを判断するには追加のmetadataが必要です。

<!-- walkthrough -->

### 4.6 walkthrough 16: concurrent publishは一つのcomplete entryへ収束する

test `concurrent_publishは同じcomplete_entryへ収束する`は、同じkeyへ複数publisherを走らせます。最初のpublisherがlockを取りcomplete entryを作ります。後続publisherはlock取得後に完成済みentryを見つけ、同じ公開状態へ収束します。重要なのは「最後に書いた方が勝つ」ではなく、同一fingerprintなら同一artifactだという前提で一個のcomplete entryを共有することです。

もし同じkeyなのにbytesが異なるなら、fingerprintの材料が不足しているか、buildが非決定的です。publisher競合を解決するだけではそのsemantic bugを直せません。artifact digestをmanifestへ入れて比較する強化が考えられます。

<!-- walkthrough -->

### 4.7 walkthrough 17: cache hitとmissの分岐

`compile_and_run`はcache directoryがあるとfingerprintを作り、`lookup_executable`を呼び出します。complete hitならcompile workspaceを作らず`run_cached_aot`へ進みます。そこでもcompatibility、engine AOT、execution policyを再検査します。cacheにあることを実行許可と同一視しません。

hit outcomeは`cache_status=Hit`とcache keyを保持し、auditのstarted eventにkeyの先頭最大12文字だけを入れます。完全なkeyをauditへ記録せず、人間が照合できる短い識別子にします。missでは通常pipelineを実行し、outcomeへ`Miss`を付けます。link完了auditがありexecutableがfileならpublishします。programが非zeroで終わってもlink自体は完成しているため、artifactは再利用可能です。

compile failureではlink completed eventがないのでpublishしません。test `compile_failureをcacheへpublishしない`はfrontendを実行不能にし、診断codeとcache inspectが空であることを確認します。これにより半完成artifactのnegative cache化を避けます。

<!-- walkthrough -->

### 4.8 walkthrough 18: publish failureは実行結果を上書きしない

cache publishが失敗すると、既に得たprogram outcomeのterminationを`InternalFailure`へ書き換えず、`execution.cache.publish_failed` diagnosticを追加します。cacheは性能最適化であり、program実行の意味を変えてはいけないからです。ただしconsumerがdiagnosticsの非空を一律にfailureと扱うと、成功したprogramを失敗として表示する可能性があります。termination、exit status、diagnostic severity相当のpolicyを合わせて読む必要があります。

<!-- walkthrough -->

### 4.9 walkthrough 19: size policyは古いentryからpruneする

`CompileCache::prune_to_size`はentry sizeと時刻を見て、上限を超えた分を古いものから削除します。LRU cacheの厳密なaccess orderではなくfilesystem metadataに基づくpolicyです。lookupのたびに時刻を更新するか、どの時刻を使うかをsourceで確認せず「完全なLRU」と呼んではいけません。

pruneとpublishが並行する可能性があるため、complete markerのないstaging entryを公開済みと数えない設計が支えになります。それでもglobal prune lockの有無、platformのmtime精度などは運用条件で変わります。test `size_policyは古いentryからpruneする`はtemporary directory上の代表ケースを保証し、全filesystemの並行semanticを証明しません。

<a id="execution-mir-lli-adapters"></a>

### 現行補足――現行版追補: cache正準化とORC entry ABI {#cycle2-v10-cache-orc}

cache fingerprintはrequest全体をJSON化してhashする前にcloneを作り、集合として定義された`cpu_features`と`plugin_identities`だけをsort/dedupします。source path、compiler revision、target、optimizationなどは従来どおり値と順序を保持します。正準化とは全fieldを並べ替えることではなく、意味上順序を持たないfieldの複数表現を一つへ写すことです。

property testは、集合の順序と完全重複だけが異なる入力が同じfingerprintになること、plugin versionやtargetなど意味の違う入力は異なるfingerprintになること、順序に意味があるfieldを潰さないことを確認します。cache hit率の改善より重要なのは、同じcompile requestがprocessや列挙順に依存せず同じkeyを持つ再現可能性です。

ORC entry検査は`define i32 @main(i32, ptr)`という一行substringから、関数定義headerの構造解析へ変わりました。quoted name、attribute、改行、parameter attributeを許容しつつ、aliasやdeclarationだけはentry定義として受理しません。`EntryAbiErrorKind`はMissingDefinition、MalformedDefinition、CallingConvention、ReturnType、Arity、ParameterType、PointerWidthを区別します。

検査はdata layoutからdefault pointer widthを読み、host幅と違えば関数pointer cast前に拒否します。続いて`ccc`、`i32` result、`(i32, ptr)`の二引数を確認します。これはLLVM verifierの代替ではありません。verifierが有効なIRと判断しても、Rust側が呼ぶ関数型とentry定義が一致するとは限らないため、実行境界固有のpreconditionとして追加されます。actual ORC module、100回resource tracker、transaction failure後のsession継続を含むfeature testがこの境界を通ります。

### 現行補足――Cycle 3追補: cache hitとnative publishを利用時に再検証する

`CacheEntryManifest` v1はkey、executable basename、size、SHA-256を持ちます。`lookup_executable_status`はJSONが読めるだけではhitにせず、format version、key、相対basename、通常file、symlink禁止、canonical root containment、size、digestを順に確かめます。失敗はmanifest corruption、fingerprint mismatch、artifact identity、content corruptionへ分かれ、`compile_and_run`はcorrupt programを起動しません。

publish側はprogramとmanifestを`sync_all`し、temporary directoryをsyncしてからcache key directoryへrenameし、cache rootもsyncします。native buildはさらにdestination lockとbackup recoveryを持ちます。fault injectionでworkspace sync後、backup後、publish後、backup削除前の各地点で停止させ、次回claim時に旧版またはcomplete marker付き新版の一方だけへ収束することを確認しました。これはmacOS hostでの結果であり、未実行のLinux/Windowsのdurabilityを同じ保証としては記述しません。

## 5　MIRとLLIを共通outcomeへ接続する

### 5.1 engine adapterの役割

ここまで見たAOT laneは、外部toolを四段に並べてnative executableを作りました。しかし`ExecutionOutcome`を返すのはAOTだけではありません。MIR interpreterとLLVM `lli`も同じ終端語彙へ投影されます。adapterの価値は、engine固有の情報を捨てることではなく、共通fieldへ写せるものとengine固有auditへ残すものを分けることにあります。

MIR engineはV09の`ExecutableMirProgram`をlibraryとして同一process内で動かします。LLI engineはLLVM付属の`lli` executableを別processとして動かします。前者はstep、call depth、allocation、trace、breakpointを直接取得できます。後者はprocess statusとstderrからしか観測できませんが、native runtime archiveを含むORC feasibilityを確認できます。この差を理解せず「JITはMIRより速い」とだけ比較しても、security、debug、failure semanticsを説明できません。

```mermaid
flowchart LR
  SRC["source"] --> FE["frontend"]
  FE --> MIR["shared MIR"]
  MIR --> I["in-process interpreter"]
  MIR --> BE["LLVM backend"]
  BE --> LL["LLVM IR"]
  LL --> LLI["external lli --jit-kind=orc"]
  I --> O["ExecutionOutcome + usage/trace"]
  LLI --> O2["ExecutionOutcome + process observation"]
```

<!-- walkthrough -->

### 5.2 walkthrough 20: MIR sourceからinterpreter threadへ

`mir_run.rs::run_mir_source`はまずrequired featureを`ExecutionEngineId::Mir`として検査します。Const profileでcapability集合が空でなければ拒否し、source fileの存在を調べます。temporary workspaceに`module.mir.json`を置き、frontendを`--emit-mir`で起動します。

frontendが成功するとJSONを`ExecutableMirProgram::load_json`へ渡し、V09で見たschema/prelink/preflightを通します。実行は64 MiB stackを持つ専用threadへ移します。

```rust
const MIR_INTERPRETER_STACK_BYTES: usize = 64 * 1024 * 1024;

let interpreted = std::thread::Builder::new()
    .name("reml-mir-interpreter".into())
    .stack_size(MIR_INTERPRETER_STACK_BYTES)
    .spawn(move || {
        // program.run("main", args, interpreter_options)
    });
```

専用stackはresource budgetの`max_call_depth`とは別物です。前者はRust host threadの物理的なstack余裕、後者はinterpreterが数えるReml call depthの論理制限です。logical budgetが正しく働いても、host stackが極端に小さければRust側の再帰で先に失敗する可能性があります。そのため両方を用意しています。

`main`のarityが1ならprogram argsを`String`の`MirValue::Array`として渡し、それ以外は引数なしにします。このadapterは任意arityのCLI bindingではありません。entry signatureを拡張するなら、frontend/backend/AOTの`main(i32, ptr)` ABIとMIR entry conventionを一緒に設計する必要があります。

<!-- walkthrough -->

### 5.3 walkthrough 21: interpreter diagnosticをterminationへ写す

interpreter resultにはoptional diagnostic、exit status、usage、trace、breakpointsがあります。adapterはcodeに応じてterminationを決めます。

- `execution.mir.budget_exhausted` → `TimedOut`
- `execution.program.panic` → `Exited`かつstatus 1
- `execution.mir.internal_failure` → `InternalFailure`
- その他のdiagnostic → `Rejected`
- diagnosticなし → `Exited`、interpreterのexit statusを使用

budget exhaustedを`TimedOut`へまとめることには情報の圧縮があります。step、allocation、wall timeのどれを使い切ったかはdiagnostic messageやaudit usageを見なければなりません。共通terminationは粗い分類、engine diagnosticは精密分類という二層構造です。

auditには`execution.mir.usage`としてsteps、peak call depth、allocation bytesを置き、`execution.mir.trace`にeventとbreakpointを置きます。traceが大量になり得るため`MirRunOptions.max_trace_events`で制限します。outcome JSONを無制限に膨らませないのもexecution resource policyの一部です。

<!-- walkthrough -->

### 5.4 walkthrough 22: host modeはprofileから決まる

MIR adapterはprofileに応じてinterpreterの`HostMode`を選びます。Deterministic/Constでは決定論的hostを使い、Normal/Debugでは許可されたcapabilityと環境を使います。ここでexecution requestのprofileが単なるoptimization presetでないことが再確認できます。host APIが時刻やrandomをどう返すかという実行意味論まで選びます。

V09で見たresource budgetは`budget_from_cli(max_steps, max_call_depth, max_allocation_bytes, wall_timeout_ms)`でCLI数値から作ります。このhelperは単位変換を明示します。wall timeoutだけmillisecondsから`Duration`へ変換し、他は既に型の単位です。CLI option名を変更するときは、値の意味とoverflow/zero policyをadapter testで確認すべきです。

### 5.5 LLI laneは何を検証するのか

`lli`はLLVM IRを直接読み、JITで実行するLLVM toolです。Remlの`lli.rs`はこれを「最終ORC実装そのもの」ではなくfeasibility laneとして使います。frontendとbackendで`module.ll`を作り、`lli --jit-kind=orc`へnative/Rust runtime archiveを`--extra-archive`で渡します。

外部processにする利点は、LLVM crashやruntime signalがReml CLI本体を直接破壊しにくいこと、timeout/process group制御を共通helperで使えることです。欠点は、詳細なmaterialization stateを直接取得できず、stderr文字列へ依存した分類が増えることです。

<!-- walkthrough -->

### 5.6 walkthrough 23: LLVM versionをfrontendより前に拒否する

LLI laneはsource/capability/policy検査後、`lli --version`を実行します。文字列から最初の`major.minor.patch`らしいtokenを探し、major 19、minor 1以上だけを受理します。

```rust
pub const SUPPORTED_LLVM_MAJOR: u32 = 19;
pub const MINIMUM_LLVM_MINOR: u32 = 1;

if !matches!(version,
    Some((SUPPORTED_LLVM_MAJOR, minor, _))
    if minor >= MINIMUM_LLVM_MINOR)
{
    // execution.jit.llvm_version_mismatch
}
```

majorを範囲で許さないのは、LLVM IR、ORC、runtime archiveのABI/API compatibilityを広く仮定しないためです。patchは制限しません。parser testは`Homebrew LLVM version 19.1.7`、`LLVM version 18.0.0`、unknownを確認しますが、全vendor文字列を保証しません。

`wrong_llvm_majorをfrontend前に拒否する` testの価値は、error codeだけでなく順序にあります。versionが不正ならsourceをcompileせず、古いLLVMに合わせたIRを偶然生成しようとしません。toolchain preflightは高価な/副作用のあるstageより先に置きます。

<!-- walkthrough -->

### 5.7 walkthrough 24: unresolved symbolとcompiler crashをstderrから分類する

`classify_lli_failure`はstderrに`Symbols not found`、`Failed to materialize symbols`、`Duplicate definition of symbol`があれば`execution.jit.symbol_unresolved`を作ります。signalがあり、`Stack dump`または`submit a bug report`があれば`execution.jit.compiler_crashed`とします。それ以外のsignalは単なる`Signaled`になります。

これはheuristicであり、structured LLVM protocolではありません。LLVMの文言変更やlocalized outputで分類が外れる可能性があります。分類が外れてもraw stderrとstatusはoutcomeへ残るため、情報が完全に失われることはありません。安定性を高めるならdedicated executorのようなmachine-readable envelopeが必要になります。

`unresolved_symbolとcompiler_crashを分類する` testは代表文字列を固定します。実LLVM processをcrashさせるintegration testではありません。この差をEvidence reviewで明示します。

<a id="execution-orc-boundary"></a>

## 6　ORC JITを便利さより境界から理解する

### 6.1 ORCとmaterialization

ORCはLLVMのJIT infrastructureで、LLVM IRから必要なsymbolをmachine codeへmaterializeし、lookupして呼び出します。materializationとは、抽象的なIR/module定義を、実行可能なaddressやobjectへ具体化する過程です。eager modeはmoduleを先にmaterializeし、lazy modeはsymbol lookup/利用に応じて遅延させます。

Remlには三つの近接経路があります。

1. 外部LLVM tool `lli --jit-kind=orc`。
2. RustからC++ bridgeをFFIで呼ぶin-process ORC。
3. `reml_orc_executor`という専用process内でbridgeを呼ぶisolated ORC。

どれもLLVM ORCを使い得ますが、信頼境界が違います。in-processは呼出しoverheadが小さくsessionを保持できる一方、native code crash、ambient environment、allocator/runtime衝突がparentへ及びます。executorはprocess境界、timeout、明示環境を使える一方、health checkとserializationが必要になります。

```mermaid
flowchart TD
  IR["validated LLVM IR"] --> ISO{"OrcIsolation"}
  ISO -->|InProcess| FFI["Rust CString → C++ LLJIT"]
  ISO -->|Executor| PROC["reml_orc_executor process"]
  FFI --> MAT{"materialization"}
  PROC --> MAT2{"--lazy?"}
  MAT -->|eager| LL["LLJIT"]
  MAT -->|lazy| LZ["LLLazyJIT"]
  MAT2 --> RES["status/stdout/stderr envelope"]
```

### 6.2 feature gateはcompile時とruntimeの二層にある

`Cargo.toml`のdefault featureは空で、`orc-jit`を有効にしないbuildではRust sourceの公開関数自体は存在しますが、`run_ir`等はstable errorを返します。

```rust
#[cfg(not(feature = "orc-jit"))]
pub fn run_ir(...) -> Result<i32, String> {
    Err("execution.jit.orc_unavailable: build with --features orc-jit".into())
}
```

これによりdefault execution crateはLLVM C++ development environmentなしでbuild/testできます。しかしAPIが存在することとengineが利用可能であることを混同してはいけません。`build.rs`はfeature無効ならrerun条件を出してreturnし、C++ bridgeやLLVM link directiveを作りません。feature有効時はLLVM 19.1+、native runtime archive、Rust runtime dynamic libraryを検査し、platform別linkを設定します。

`reml_orc_executor --self-check`はfeature無効buildでexit 125と`execution.jit.orc_unavailable`を返します。SCC2-X0004はこの拒否を実測しています。これは「ORCテストが失敗した」のではなく、default artifactがORC capabilityを持たないという期待された境界です。

<!-- walkthrough -->

### 6.3 walkthrough 25: executor healthをschemaで握る

parentはrequestを渡す前に`check_orc_executor`を呼び、2秒timeoutで`--self-check`します。成功statusだけでなくstdout JSONをparseし、`schema == reml.execution.orc-executor-health/1`、`orc_jit == true`を要求します。

```rust
if value.get("schema").and_then(Value::as_str)
    != Some(ORC_EXECUTOR_HEALTH_SCHEMA)
{
    return Err("executor self-check schema mismatch".into());
}
if value.get("orc_jit").and_then(Value::as_bool) != Some(true) {
    return Err("executor was built without the orc-jit feature".into());
}
```

同名binaryが存在しexit 0でも、古いprotocolやfeature無効なら使いません。health schemaはparent/child compatibilityの小さなwire contractです。version fieldを暗黙に推測するよりfail closedにできます。

<!-- walkthrough -->

### 6.4 walkthrough 26: in-process環境隔離の不可能を明示する

`OrcIsolation::InProcess`でenvironment mapが非空、または`inherit_environment=false`なら拒否します。in-process native codeはparent processのenvironmentを共有するため、子processのように`env_clear`して局所環境を作れません。利用者が明示的に`--inherit-env`へ同意し、追加envを渡さない場合だけ許可します。

このbranchはsecurity featureを「実装したふり」にしない好例です。process global environmentを一時的に書き換えてからJIT callし、後で戻す案は、他threadとのrace、native libraryのcached getenv、panic時復元などの問題を持ちます。Remlはその擬似隔離を採用せず、厳密な環境制御が必要ならexecutorを選ばせます。

### 6.5 macOS allocator sanitationの局所性

macOSでexecutor modeかつambient environmentを継承しない場合、`executor_environment`が`MallocNanoZone=0`、`TMPDIR`、`LC_ALL`および内部markerを加えます。コメントでは、Rust dynamic runtimeとforce-loaded native archiveのあいだでparser handleを受け渡す際にnano allocator境界が不安定になる事情を説明しています。

内部marker `REML_ORC_INTERNAL_SANITIZE_MALLOC_ENV`は、executorのmainが内部制御値を利用者programへそのまま渡さないための印です。これは一般ユーザーが指定するcapabilityではありません。テストでは、sanitized環境がexecutor起動時だけnano allocatorを無効化することを確認します。ただしmacOS以外ではbranch自体が異なるため、これは全platformのallocator問題を解決するものではありません。

### 6.6 symbol allowlistをIRの宣言から作る

JITは現在のprocessのsymbolを検索できるため、無制限に許すとIRが任意のnative functionを呼び出せます。`external_symbols`はLLVM IRの`declare`行から`@name(`を抽出します。`validate_symbol_allowlist`は、contractsの`jit_runtime_symbols()`、明示的なextra、`llvm.*` intrinsicだけを許します。

```rust
let allowed: BTreeSet<String> = jit_runtime_symbols()
    .map(str::to_owned)
    .chain(extra.iter().map(|s| (*s).to_owned()))
    .collect();
let rejected = external_symbols(ir)
    .into_iter()
    .filter(|s| !s.starts_with("llvm.") && !allowed.contains(s));
```

これはLLVM parserではなくtext scanです。代表的な`declare`形式やquoted symbolには対応しますが、attributeや改行を含むあらゆる合法なIR spellingを完全に理解するとは限りません。重要なのは、このpreflightだけをsandboxと呼ばないことです。C++側の`DynamicLibrarySearchGenerator::GetForCurrentProcess`はlookup能力を持つため、preflight parserの完全性がsecurityに影響します。強い敵対入力を扱うなら、LLVM APIでdeclaration一覧を取得するか、executorをOS sandboxへ入れる追加の防線が必要です。

<!-- walkthrough -->

### 6.7 walkthrough 27: native symbolはcapabilityと二重宣言を要求する

`OrcOptions.allowed_symbols`が非空なのにcapabilitiesに`native`または`ffi`が含まれていなければ、`execution.capability.denied`になります。逆にcapabilityだけあっても、symbol名がallowed listになければ拒否されます。つまり、粗いauthorityと細かいsymbol allowlistの両方が必要です。

`dynamic_library` capabilityは現在`execution.jit.dynamic_library_unsupported`で拒否されます。path、ABI、hashが宣言されるまではfail closedとするmessageになっています。動的libraryをロードできるAPIがまだない状態で、native symbol機能へ曖昧にfallbackしません。

`plugin` capabilityは`reml_std_system_runtime_bootstrap_plugin`をpolicy symbolへ追加します。これも任意のplugin symbolをすべて許可するのではなく、bootstrapの入口となる1個だけを追加する仕組みです。test `plugin_bootstrapはplugin_allowlist経由で解決する`はfeature有効時の期待経路を確認するものですが、default suiteで実bridgeを動かした証拠とは区別します。

### 6.8 entry ABIをmaterialization前に検査する

ORC bridgeはlookupしたaddressを`int (*)(int, char **)`としてcallします。LLVM IR側のentryが違うsignatureなら、関数pointer cast後のcallはundefined behaviorになり得ます。Rust側はtextで`define i32 @main(i32 `またはquoted nameを探し、同じ行に`ptr `があることを要求します。

```rust
pub fn validate_entry_abi(ir: &str, entry: &str) -> Result<(), String> {
    let expected = format!("define i32 @{entry}(i32 ");
    // quoted formも確認
    if /* line starts and contains ptr */ { Ok(()) }
    else { Err("execution.jit.entry_abi_mismatch: ...".into()) }
}
```

<!-- walkthrough -->

### 6.9 walkthrough 28: ABI mismatchでnative callへ入らない

test `entry_abi不一致をmaterialization前に拒否する`は、戻り型や引数が異なるIRを与え、bridge call前にerrorとなることを確認します。この検査のpreconditionは、IRのentry definitionが1行のexpected spellingであることです。これはLLVM parser/verificationより前の軽量なguardであり、完全な型systemではありません。

C++側でも`verifyModule`はIRの内部整合性を検査しますが、「RemlがこのaddressをどのC ABIでcallするか」はLLVM module単体からは自動的に分かりません。したがって、Rust側のapplication ABI checkが必要です。

<!-- walkthrough -->

### 6.10 walkthrough 29: frontend/backend後にもう一度IRを検査する

`run_orc`はsource、jit capability、isolation、executor health、common policy、symbol policyを先に検査します。その後frontend/backendを実行し、`module.ll`を文字列として読みます。ここでsymbol allowlistとentry ABIを検査して初めてmaterializationへ進みます。

compile stageがtimeoutなら`execution.jit.compile_timed_out`、nonzero終了ならfrontend/backend固有のcode、program起動前のtool errorなら`compiler_unavailable`になります。AOTと同様に、compiler failureとprogram exitを分けます。

```mermaid
flowchart TD
  R["OrcOptions"] --> J{"jit capability?"}
  J -->|no| RJ["Rejected"]
  J -->|yes| I{"isolation valid?"}
  I --> EH["executor health if needed"]
  EH --> FE["frontend"]
  FE --> BE["backend"]
  BE --> SA["symbol allowlist"]
  SA --> ABI["entry ABI"]
  ABI --> M["eager/lazy materialization"]
  M --> O["outcome"]
```

### 6.11 C++ bridgeのownership

feature有効時、RustはIR、entry、argsを`CString`にし、pointer配列と4096-byte error bufferを作ります。NULを含む値は`CString::new`で拒否します。call中はvectorとCStringがscope内にありpointerは有効です。bridgeは成功ならexit code、失敗ならNUL終端errorを返します。

C++の`reml_orc_run_ir`はnative targetを一度初期化し、LLVM contextとmoduleを作ります。`parseIR`後に`verifyModule`し、`LLJITBuilder().create()`、current process symbol generator、resource tracker、`addIRModule`、`lookup(entry)`、typed function call、tracker removeの順に進みます。

<!-- walkthrough -->

### 6.12 walkthrough 30: ResourceTrackerで一回分を解放する

ORCのmachine codeやsymbolはJIT instanceへ登録されます。trackerを持たず毎requestでmoduleを追加し続ければ、長時間動作するprocessでresourceが増え続けます。one-shotの`reml_orc_run_ir`はmain JITDylibにtrackerを作り、call後に`tracker->remove()`を実行します。remove時のerrorもbridge errorとして返します。

feature-gated test `resource_trackerを100requestで解放できる`は100回の実行を通じてこのlifecycleを観測する設計ですが、本巻作成時のdefault feature testでは実行されません。ソースにtestが存在することと、現環境でpassしたことは分けて記録します。

### 6.13 session、generation、failure transaction

`OrcSession`はopaque C++ handleを所有し、`Drop`で`reml_orc_session_destroy`を一度呼びます。C++側の`RemlOrcSession`は1つの`LLJIT`、tracker vector、`next_generation`を持ちます。`add_and_run`ごとに`reml.generation.N`という新しいJITDylibを作るため、同名の`main`を別のgenerationへ置けます。

moduleの追加またはlookupに失敗したときはそのtrackerをremoveし、generationを進めません。成功したときだけexit codeを返し、generationをincrementし、trackerをvectorへ保持します。session destroy時はtrackerをreverse orderでremoveします。これはcompiler sessionにおける小さなtransactionです。失敗したmoduleが次のrequestのsymbol tableを汚さず、成功したgenerationはsession終了まで生き残ります。

<!-- walkthrough -->

### 6.14 walkthrough 31: lazyとeagerの違いを過大評価しない

eager one-shotは`LLJIT`へ`addIRModule`、lazyは`LLLazyJIT`へ`addLazyIRModule`します。どちらも最後にentryをlookupして実行するため、小さな単一関数のprogramでは観測差が小さい可能性があります。`reml_jit_bench`はfunction数を変えたmoduleに対してpercentileやpeak RSSを測る入口を用意していますが、feature無効時はunavailable branchとなります。

本巻はbenchmark binaryの存在を性能優位の証拠にしません。hardware、LLVM build、warm-up、sample数、eager/lazy/sessionの実測JSONがない限り、数値thresholdを主張しません。materialization policyの意味と測定方法を説明するに留めます。

### 6.15 program panicとcompiler failure

executorのstderrに`PANIC: Runtime Error`があれば、`classify_program_stderr`は`execution.program.panic` diagnosticを付けますが、termination自体は通常の`Exited`であり得ます。runtime panicは利用者programが定義されたpanic経路へ達した結果であり、ORC compilerがcrashしたのではありません。

一方、executorが終了コード125で終了し、かつstderrに`execution.jit.materialization_failed:`を含む場合は、internal materialization failureとして扱います。timeoutは`TimedOut`、signalは`Signaled`へ写します。この分類はdedicated executor protocolのexit conventionに依存するため、executor側を変更するとparent testも同時に直す必要があります。

### 6.16 ORC境界で保証されないこと

ここまでのguardを並べても、ORC laneは一般的な敵対コード向けのsandboxではありません。allowlistされたnative runtime symbol内のbug、LLVM JIT自体の脆弱性、in-process memory corruption、executorのOS権限、syscall制限は別問題です。executor processへ分けることはcrash containmentと環境制御を改善しますが、filesystem/network namespaceやseccomp相当の機能を自動的に提供しません。

また、default test suiteはsymbol parser、ABI guard、health schemaなどpure Rust部分を検証する一方、C++ bridgeの実行は`orc-jit` featureと外部LLVM/runtime artifactを必要とします。Evidence reviewではこの境界を「未確認」とします。sourceを詳細に読んだことは、build/link/runが現環境で成功した証拠の代わりになりません。

<a id="execution-core-wasm"></a>

## 7　Core WebAssemblyをartifact contractとして作る

### 7.1 WebAssemblyは「移植可能なnative executable」ではない

WebAssembly、略してWasmは、stack machine風の命令とtyped function、linear memory、table、import/exportを持つportable binary formatです。native objectと違い、hostがmoduleをvalidateし、importを解決し、instanceを作ってからexportを呼びます。したがって「wasm32へcodegenすれば完了」ではありません。どのfeatureを許すか、何をimport/exportしてよいか、memoryやfuelをどこまで与えるかがartifact contractになります。

Core WebAssemblyはComponent Modelより下位のmodule形式です。Core function signatureは整数やfloat、reference等の低水準typeを扱い、String、record、variantのようなlanguage-level値を直接表す公開interfaceではありません。本節のprivate reactorはimport-freeで`reml_core_entry_v1`をexportし、必要ならmemoryと明示public functionをexportします。

reactorとは、commandの`_start`のようにinstantiate直後の一回実行を主目的とせず、hostがexport functionを選んで呼ぶmodule形態です。RemlのCore laneでは`reml_core_entry_v1: () -> i32`がprivate entryとなります。「private」とはWasm binaryのexportでないという意味ではなく、Reml内部host contract用で、最終利用者向けnative `main`ではないという意味です。

### 7.2 target contractはstring以上の意味を持つ

`compile_core_wasm_impl`は`ExecutionTargetContract::wasm32_core`を作ります。build-onlyならhost profileは`None`、executeなら`Wasmtime`です。`options.target`が`wasm32-unknown-unknown`でなければ`execution.target.mismatch`を返します。

`unknown-unknown`は「何でも動く」の意味ではありません。OSとenvironmentを前提にしないbareなWasm targetです。filesystem、network、clock等のWASI importを暗黙に使わず、portable runtime C sourceもfreestandingでcompileします。WASI commandは別の`wasm32-wasip2` contractを使います。

```mermaid
flowchart TD
  T["requested target"] --> C{"typed target contract"}
  C -->|wasm32-unknown-unknown reactor| CORE["Core lane"]
  C -->|wasm32-wasip2 reactor| CMP["Library Component lane"]
  C -->|wasm32-wasip2 command| WASI["WASI command lane"]
  C -->|native| NAT["native AOT / JIT"]
  C -->|mismatch| R["Rejected; no fallback"]
```

同じcanonical target `wasm32-wasip2`でもentry modelがreactorかcommandか、host profileがNoneかWasmtimeかで契約が違います。target stringだけをCLI分岐に使うと、この差を失います。

### 7.3 toolchain discoveryとversion pin

`CoreWasmToolchain`はfrontend、backend、`llc`、`wasm-ld`、`clang`、portable runtime source、component adapter source、WASI command adapter sourceを持ちます。環境変数`REML_FRONTEND`等でtool pathを明示でき、指定がなければrepository candidateまたはcommand名を使います。

preflightは各toolに対して`--version`を実行し、最初の非空行を得ます。clangとllcはmajor 19、wasm-ldは19〜21だけを許します。LLVM IR producer/consumerのmajorを揃えつつ、linkerは互換範囲を少し広く取るpolicyです。

<!-- walkthrough -->

### 7.4 walkthrough 32: version mismatchをartifact生成前に返す

入力がclang 18、llc 19.1、wasm-ld 20なら`validate_wasm_tool_version_map`はclangに対して`execution.wasm.toolchain_version_unsupported`を返します。これはsource fileを確認した後ですが、frontend stageを起動する前です。後段のlink failureでstderr文字列だけが出るより、どのtool contractが不正かを`toolchain_preflight` stageで伝えられます。

version parserは各tokenから先頭の非数字を剥ぎ、最初のnumeric majorを読みます。`Apple clang version 19.1.0`のような形に対応しやすいが、vendor独自の年号を先に含む文字列などでは誤認し得ます。testはsupported output shapeをいくつか確認するだけで、全distributionを保証しません。

### 7.5 artifact graphを組み立てる

workspaceにはMIR、LLVM IR、Reml object、portable runtime object、optional adapter object、最終`module.wasm`が置かれます。Core reactorの基本経路は次のとおりです。

```mermaid
flowchart LR
  SRC["source"] -->|frontend| MIR["module.mir.json"]
  MIR -->|backend --target wasm32-unknown-unknown| IR["module.ll"]
  IR -->|llc -mtriple wasm32-unknown-unknown| O1["module.o"]
  C["portable_core.c"] -->|clang freestanding| O2["portable_core.o"]
  O1 --> LD["wasm-ld --no-entry"]
  O2 --> LD
  LD --> MOD["module.wasm"]
  MOD --> VAL["wasmparser validator + surface"]
  VAL --> MAN["manifest.json"]
  VAL --> RUN["optional Wasmtime"]
```

portable runtimeは`--target=wasm32-unknown-unknown -Oz -ffreestanding -fno-builtin -nostdlib -c`でcompileします。host libcを暗黙linkしないためのflag群です。`-ffreestanding`だけでmemory safetyが保証されるわけではないが、standard hosted environment依存を避けます。

linkerは`--no-entry`と`--export=reml_core_entry_v1`を使います。native `main`やWASI `_start`を要求しません。public function export modeではMIRからexplicit public functionだけを選び、component adapter functionもlink/exportします。

<!-- walkthrough -->

### 7.6 walkthrough 33: stage runnerがdiagnosticを正規化する

Wasm laneの`run_stage`は`Command::output()`でtoolを起動し、timingを記録します。AOT共通の`command_output`と違い、stage timeoutやsignal forwardingを引数に持ちません。この実装差を見落として「Wasm compile stageにも同じtimeoutが効く」と主張してはいけません。execution timeoutはWasmtime側にありますが、clang/llc/wasm-ld stageのhard timeoutはこの関数にはありません。

process起動失敗は`execution.wasm.<stage>_unavailable`、nonzero終了は`execution.wasm.<stage>_failed`になります。ただしbackendのstderrが`target.wasm.runtime_symbol_unavailable`を含む場合、そのstable codeを維持します。backendがportable runtimeで提供されないsymbolを要求した問題を一般的なbackend failureへ潰さないためです。

成功したstageは`execution.stage_completed` auditを追加します。Core laneのstage順はfrontend、WASI adapter（optional）、backend、llvm object、guest runtime、component adapter（optional）、link、validate、execute（optional）となります。AOTの固定四stageとは別contractです。

### 7.7 validationはsyntaxだけでなくsurfaceを読む

`validate_surface`はまず`wasmparser::Validator`へ明示feature集合を渡します。MVP、mutable global、sign extension、reference types、bulk memoryを許します。SIMD等を初期allowlistへ入れていないので、そのinstructionを含むmoduleはvalidatorで拒否されます。

次に`Parser::parse_all`でsectionを巡り、import名、export名、memory/table数を集めます。Core private reactorではimportが一つでもあれば拒否します。`reml_core_entry_v1`が必須で、許されるexportは`memory`、private entry、MIRから得た明示public exportだけです。

```rust
if !surface.imports.is_empty() {
    return Err(format!("Core reactor has undeclared imports: {:?}",
                       surface.imports));
}
if !surface.exports.contains("reml_core_entry_v1") {
    return Err("Core reactor is missing reml_core_entry_v1".into());
}
```

<!-- walkthrough -->

### 7.8 walkthrough 34: minimal private entryを受理する

SCC2-X0010とunit testは、importなし、`reml_core_entry_v1`とmemoryだけを持つ最小Wasm bytesを`validate_surface`へ渡します。validatorが成功し、surfaceの必須entryを満たすためacceptedとなります。外部clang/llc/wasm-ldを起動しないpure validator testなので、default環境でも再現できます。

この成功が証明するのはinitial allowlistが最小moduleを受理することだけです。Reml sourceからそのbytesを生成できること、portable runtimeとlinkできること、Wasmtimeで実行できることには、別のend-to-end証拠が必要です。

<!-- walkthrough -->

### 7.9 walkthrough 35: importとSIMDを拒否する

`validator_rejects_imports_and_simd_outside_initial_allowlist`は二種類の失敗を確認します。importを持つCore reactorはsurface policy違反、SIMD instructionを持つmoduleはfeature allowlist違反です。同じ`execution.wasm.validation_failed`へ投影されても、messageと失敗層が違います。

import禁止は「Wasmは外部関数を使えない」という一般原則ではありません。WASI command内部Core moduleはPreview 1 importの限定allowlistを持ちます。artifact kindごとに許可surfaceを変えます。

### 7.10 WASI command入力用Core surface

`validate_wasi_command_surface`は`wasi_snapshot_preview1`のargs、environment、clock、fd、path、proc_exit、randomに関する11個のimportだけを許します。exportは`_start`と`memory`だけを許し、両方を必須とします。このCore moduleは最終公開artifactではなく、後段のPreview 1→Preview 2 adapterへ渡す内部表現です。

Preview 1 importを最終Componentのcapabilityと同じだと思ってはいけません。adapterがinterfaceを変換し、最終component metadataからactual Preview 2 importsを再抽出してcapability reconciliationします。二段検査により、内部shimのallowlistと公開component authorityを別々に確認します。

### 7.11 public exportはMIRの可視性と型から選ぶ

`public_component_export_names`は`module.mir.json`を読み、functions配列からpublic function候補を抽出します。単に全function名をwasm-ldへ`--export`するのではありません。private helperを公開ABIへ漏らさず、componentで表現できる型かを`validate_public_component_type`で検査します。

型をstringとして受け取るこのvalidatorは、許されるscalar/aggregate shapeを限定します。unsupported typeを後段canonical ABI errorまで進めず、`execution.component.public_surface_invalid`としてfrontendに近い位置で拒否します。型表現を変更するとV08のMIR wire、ここでのparser、WIT mappingを同時に直す必要があります。

### 7.12 artifact manifestは再現条件の記録である

retained artifactを作る場合、Core laneは`WasmArtifactManifest`を書き出します。fieldにはschema、compiler version、typed target contract、artifact kind、entry model、toolchain version、各段階のdigest、imports/exports/capabilities、validation flag、size、limitsが含まれます。

digestはsource、MIR、LLVM IR、object、portable runtime object、final moduleを含みます。component/WASI adapterを使う場合は、それらも加えます。これは最終moduleのdigestだけでなく、どの中間入力から作られたかを監査できるprovenanceです。

```mermaid
flowchart TD
  S["source digest"] --> M["manifest.json"]
  MIR["MIR digest"] --> M
  IR["LLVM IR digest"] --> M
  OBJ["object/runtime digest"] --> M
  MOD["module digest + size"] --> M
  TC["toolchain versions"] --> M
  SURF["imports/exports"] --> M
  LIM["fuel/memory/timeout"] --> M
```

`write_wasm_artifact_manifest`は書き出し前に`manifest.validate()`を呼びます。JSON serializeできるだけでは公開せず、target contractとartifact kind、digest shape、size/surface等のcontract違反を検出します。manifestのwrite failureは`publish` stageの拒否になり、build successを完成artifactとして返しません。

### 7.13 Wasmtimeの三重resource limit

execute modeはWasmtimeの`Config`でfuel consumptionとepoch interruptionを有効にします。`StoreLimitsBuilder`でlinear memoryを64 MiBに制限し、fuelを10,000,000に設定します。timeoutはdefaultで30秒であり、別threadがchannelを`recv_timeout`し、期限までにcancelを受けなければengine epochをincrementします。

fuelはWasm instructionの実行に伴って消費する論理budgetです。wall clock timeoutと違い、hostが忙しくてscheduleされない時間は直接数えません。epoch interruptionはhost側のdeadline signalであり、compiled codeがinterrupt checkへ到達したときにtrapします。memory limitはlinear memory growthを制限します。これら三つは互いに代替するものではなく、それぞれ異なるresourceをカバーします。

<!-- walkthrough -->

### 7.14 walkthrough 36: Core entryをtyped functionとして呼ぶ

validator通過後、`Module::new`、`Store::new`、limiter/fuel/deadlineの設定、`Instance::new`の順に進みます。import-freeなので`Instance::new`へ空sliceを渡します。exportは`get_typed_func::<(), i32>(..., "reml_core_entry_v1")`で取得します。

typed function lookupにより、entryが存在してもsignatureが違えばcall前にerrorになります。surface validatorは名前を確認し、Wasmtime typed lookupがtypeを確認する二段防線です。call resultのi32をprogram exit statusとしてoutcomeへ写します。

### 7.15 trap分類

`wasm_execution_diagnostic_code`はWasmtimeのerrorを調べます。`OutOfFuel`、`StackOverflow`、`Interrupt`は`execution.wasm.resource_limit`、memory limit/minimum sizeに関連するmessageも同code、checked integer division/remainderのruntime symbolに関するtrapは`execution.program.panic`、その他は`execution.wasm.trap`となります。

message substringへ依存する枝があるため、Wasmtimeのversion変更によって分類が変わる可能性があります。manifestにはwasmtime versionを記録し、testでは代表的なtrapをstable limit diagnosticへ写します。ただし、すべてのtrap taxonomyを構造的に網羅しているわけではありません。

<!-- walkthrough -->

### 7.16 walkthrough 37: oversized memoryをinstance化前後で拒否する

`memory_limit_rejects_oversized_core_instance`はlimitより大きなminimum memoryを要求するmoduleを作り、Wasmtime store limiterが拒否することを確認します。これはguestが実行中に`memory.grow`する場合だけでなく、initial memory要求にもlimitが効くことを示します。

一方、64 MiBはWasm process全体のresident memory上限ではありません。compiled machine code、engine metadata、host Rust allocation、artifact bytesはlinear memory limiterの外にあります。「Wasm実行は総メモリ64 MiB以内」と書くのは誤りです。

### 7.17 portable runtimeのRC stress

test `portable_runtime_rc_stress_reuses_memory`はportable runtimeのreference counting/allocation経路を繰り返し実行し、memory再利用を観測します。これはguest runtimeが直線的にlinear memoryを消費し続けないことの代表的な証拠です。ただし、general-purpose allocatorの全fragmentation patternやmulti-thread safetyを証明するものではありません。

portable runtime sourceはexecution crateから見ればtoolchain inputであり、詳細実装は後続runtime分冊で扱います。本巻では、digestをmanifestへ入れ、artifact key/provenanceの一部にすることが重要です。

### 7.18 Core laneのbuild-onlyとexecute

`compile_core_wasm_module`はpublic function exportを含むbuild-only、`compile_core_reactor_module`はprivate reactorのbuild-onlyであり、`compile_and_run_core_wasm`はprivate reactorをWasmtimeで実行します。三つは同じimplのboolean組合せですが、public API名で意図を固定します。

boolean parameter三個は内部で読み違えやすいです。将来laneが増えるならenum modeへ置換し、無効な組合せを型で表せなくする改善余地があります。現行ではwrapperだけがimplを呼ぶことで組合せを局所化しています。

### 7.19 Core Wasmで保証されないこと

現行validatorは明示Wasm featureとsurfaceを検査しますが、guestのsemantic correctness、constant-time性、全host side channelに対する安全性は保証しません。fuel、memory、timeoutも総CPU/総memoryのOS-level quotaではありません。import-free reactorはhost syscallを直接importしませんが、runtime実装のpure性を別途確認する必要があります。

また、unit testはpure WAT/bytesとWasmtimeを使う枝を多くカバーする一方、現環境のclang/llc/wasm-ld/backendによるend-to-end buildは本巻では未確認です。toolchain version checkのsource説明と、実toolが存在してartifactを生成した証拠とは混同しません。

<a id="execution-component-wasm"></a>

## 8　Core moduleを型付きComponentへ持ち上げる

### 8.1 Component Modelが解決する問題

Core Wasmのfunction parameterはi32/i64等です。文字列ならlinear memory上のpointerとlength、recordならfieldをflattenした複数値、variantならdiscriminantとpayloadへ下げなければなりません。producerとconsumerが別々にlayoutを推測すればABIが壊れます。

WebAssembly Component Modelは、Core moduleをより高水準なinterface typeと結び付け、world、instance、resource、canonical ABIを持つcomponent artifactにします。WIT（WebAssembly Interface Types）は、そのinterfaceを人間可読に記述する言語です。Reml repositoryでは`runtime/abi/wit/reml-program`の`reml:program@0.1.0` packageと`library` worldが正本になります。

canonical ABIは、WITのstring/list/record/variant/option/result等をCore Wasmの値とlinear memory操作へ落とす標準的な規約です。ここで「canonical」はReml独自の唯一正しいABIという意味ではなく、Component Model toolchainが共有するlower/lift conventionという意味です。

```mermaid
flowchart LR
  R["Reml public function"] --> M["Core export + adapter ABI"]
  W["WIT library world"] --> META["embedded component metadata"]
  M --> ENC["ComponentEncoder"]
  META --> ENC
  ENC --> C["module.component.wasm"]
  C --> H["Wasmtime typed component API"]
```

### 8.2 targetとentry model

library componentは`ExecutionTargetContract::wasm32_wasip2(ExecutionEntryModel::Reactor, host_profile)`を使います。WASI commandと同じwasip2 familyでも、entry modelはreactorです。hostが`run`や`echo-int`等のexportを選んでcallします。

`compile_library_component_impl`はtarget mismatchを最初に拒否し、temporary/retained artifact directoryを用意します。その後`core_options.target`を一時的に`wasm32-unknown-unknown`へ変え、`compile_core_wasm_module`を再利用します。最終outcomeのtargetは元のwasip2へ戻します。

この一時変換はcontractのごまかしではありません。内部Core moduleはunknown-unknownのimport-free reactorとして生成し、それをcomponent envelopeへ持ち上げた最終artifactがwasip2 componentになります。中間表現と公開artifactのtargetを分けています。

<!-- walkthrough -->

### 8.3 walkthrough 38: public export名をWIT名へ変換する

MIRから抽出したpublic function名はRemlのnaming conventionに従っています。contractsの`reml_name_to_wit`がsnake_case等をWIT nameへ写し、`echo_int`なら`echo-int`となります。aggregate helperはCore側で`reml_component_echo_string`等のadapter exportを使うため、mappingはfunctionごとにcore export名とWIT名のpairになります。

変換に失敗すればcomponentizeへ進まずerrorにします。WIT名の予約規則やcharacter制約をlink後に発見すると、使えないCore artifactを公開してしまうからです。名前変換は表示整形ではなくABI surfaceの決定です。

### 8.4 Core exportをcanonical prefixへrenameする

`LibraryExportRenamer`は`wasm_encoder::reencode::Reencode`を実装し、Core moduleのexport sectionを再encodeします。private entry `reml_core_entry_v1`を`cm32p2||run`、memoryを`cm32p2_memory`、reallocを`cm32p2_realloc`、initializeを`cm32p2_initialize`へ変えます。明示public exportは`cm32p2||<wit-name>`へ変えます。

```rust
let name = if export.name == "reml_core_entry_v1" {
    "cm32p2||run"
} else if export.name == "memory" {
    "cm32p2_memory"
} else if export.name == "reml_component_realloc" {
    "cm32p2_realloc"
} else if let Some(wit_name) = self.public_exports.get(export.name) {
    canonical_name = format!("cm32p2||{wit_name}");
    &canonical_name
} else {
    export.name
};
```

このprefixはComponent encoderがembedded metadataとCore exportを結び付けるための規約です。公開WIT nameをそのままCore exportにするだけでは、memory/reallocやlowering conventionを解決できません。

unknown exportは元の名前を保ちますが、前段のCore surface validatorが許可外exportを拒否しています。renamer単体がsecurity boundaryを担うのではなく、前段のallowlistと組み合わせます。

### 8.5 WIT source digestを再現条件へ含める

`wit_source_digest`はWIT directory内のsourceを読み、path順にcanonicalなpayloadを作ってdigest化します。Core bytesが同じでもWIT worldが変わればcomponent interfaceが変わるため、WIT digestはartifact provenanceに必須です。

たとえば`echo-int: func(s64) -> s64`を`u64`へ変えた場合、Core ABIが偶然同じi64表現であってもinterface semanticは変わります。component digestだけでも差は検出できますが、manifestにWIT digestがあれば原因を追跡しやすくなります。

<!-- walkthrough -->

### 8.6 walkthrough 39: metadataを埋めてcomponentizeする

`componentize_with_exports`はWIT directoryを`Resolve::push_dir`でparseし、指定worldを選びます。選ばれたworld名が期待値と一致することを再確認し、world export名を集めます。次に`embed_component_metadata`でUTF-8 string encodingのmetadataをCore moduleへ埋めます。

`ComponentEncoder`はmoduleを受け取り、validationを有効にし、legacy nameを拒否してencodeします。最後に生成したcomponentをdecodeし、expected exportがworld surfaceに存在するか`validate_component_metadata`で確認します。encodeの成功だけでなく、decode後の意味も再検査するround tripになっています。

```mermaid
sequenceDiagram
  participant C as Core module
  participant W as WIT Resolve
  participant E as ComponentEncoder
  participant D as decode validator
  W->>W: parse directory + select library world
  C->>C: rename canonical exports
  W->>C: embed metadata UTF-8
  C->>E: validated core + metadata
  E-->>D: component bytes
  D->>D: expected world exports present?
```

### 8.7 manifestをCoreからComponentへ更新する

Core laneが書いた`manifest.json`を読み、target contractをwasip2 reactorへ、artifact kindを`component`へ、entry modelを`reactor`へ更新します。toolchainへWasmtimeとwit-component versionを加え、core module、component、WITのdigestを記録します。exportsはWIT名に置き換え、imports/capabilitiesは空にします。sizeはcomponent bytes、limitはfuel 10,000,000となります。

既存manifestを一から作り直さず更新することで、source/MIR/LLVM/object/runtimeのprovenanceを維持します。一方、古いfieldがcomponent contractと矛盾しないよう`write_wasm_artifact_manifest`のvalidateを最後に通します。

<!-- walkthrough -->

### 8.8 walkthrough 40: typed scalar invocation

execute modeはcomponent modelとfuel consumptionを有効にしたWasmtime engineを作り、componentをloadします。import-free libraryなので空のcomponent linkerを使います。instanceから`run`を`get_typed_func::<(), (i32,)>`、`echo-int`を`get_typed_func::<(i64,), (i64,)>`で得ます。

`echo-int`へ41を渡し、41が戻ることを確認します。これは単にfunctionの存在を確かめるtestではありません。WIT s64、canonical ABI、Core export mapping、Wasmtime lift/lowerが同じ値を往復させることを確認します。

`run`のstatusをprogram exit statusとしてoutcomeへ写しますが、echo conformanceのfailureは`execution.component.failed`となり、statusを返しません。実行programの意味とcomponent adapterのconformance checkが、現在同じlaneに含まれている点を押さえておきます。

<!-- walkthrough -->

### 8.9 walkthrough 41: stringとlistのownership境界

`echo-string`はRust `String`をcomponent typed functionへ渡し、同じUnicode文字列`Reml Component 🦀`が返ることを確認します。canonical ABIはUTF-8 bytesをguest memoryへlowerし、pointer/lengthをadapterへ渡し、戻り値をhost `String`へliftします。`reml_component_realloc`はguest側buffer確保の契約を担います。

`echo-list`は`Vec<i64>`の`[1, -2, 3, 5, 8]`を往復させます。listは要素列をlinear memoryへ配置するため、scalar一個に比べてallocation、alignment、length semanticsが加わります。adapter sourceの詳細はruntime/ABI分冊へ譲りますが、execution laneはexportの存在、component validation、typed resultの一致を確認します。

<!-- walkthrough -->

### 8.10 walkthrough 42: record、variant、option、result

Wasmtimeのdynamic `component::Val`を使い、record `{x: 13, y: 21}`、variant `integer(34)`、option `some(55)`、result `err(89)`を往復させます。これらはi64だけでなくtagとpayload、field orderを持ちます。WIT metadataとadapterがずれていれば、decode、lookup、call、result比較のどこかで失敗します。

dynamic APIを使うのは、各aggregate型のRust generated bindingをこのtestへ持ち込まず、runtime value shapeを直接組み立てるためです。型安全性がないという意味ではなく、Wasmtimeがfunction signatureに対して`Val` shapeをruntime検査します。

### 8.11 conformance testを読む

`scalar_library_world_becomes_valid_component`は手書きWAT core moduleをcomponentizeし、WIT worldに沿うcomponentを得ます。外部toolchainを使わずmetadata/export mappingを直接検証します。

`conformance_wit_has_expected_canonical_abi_signatures`はWIT parserの`ManglingAndAbi`を使い、world itemに期待するcanonical signatureがあるか確認します。`aggregate_canonical_abi_round_trips_through_component`はaggregate値を実際に往復させます。三件を合わせるとsource WIT、encoded component、runtime callの三層を覆います。

それでも、Reml frontendが任意のuser-defined record/variantを同じadapterへlowerできることまですべて保証するわけではありません。test fixtureにある固定exportと型shapeが中心です。public surfaceを拡張するときはMIR type validator、WIT world、adapter C、renamer、conformance invocationを一組で増やします。

### 8.12 Component laneで失敗をどう返すか

Core buildが失敗したら、そのoutcomeのtargetだけを戻して返します。componentize、manifest更新、Wasmtime callのどこかが失敗するとterminationを`Rejected`、exit statusをNoneにし、stage `component`のdiagnosticを追加します。messageが`execution.wasm.`で始まればそのcodeを維持し、それ以外は`execution.component.failed`へまとめます。

Component runtime trapをすべてprogram exitとして扱わないのは、現在のlaneがconformance validationも兼ねるためです。将来production component runnerとbuild conformanceを分けるなら、program-defined error/resultとhost validation failureのtaxonomyを細分化する必要があります。

<a id="execution-wasi-command"></a>

## 9　WASI commandへauthorityを明示的に与える

### 9.1 WASIとambient authority

WASIはWebAssembly System Interfaceで、filesystem、stream、clock、random等のhost serviceをcomponent/interfaceとして提供します。WASI 0.2はComponent ModelとPreview 2 interfaceを中心としています。本巻のcommand laneは`wasi:cli/command`として公開します。

ambient authorityとは、programが明示的なhandleや宣言なしに、process環境から暗黙に得る権限です。native processが全environment variableやcurrent directoryを継承するのが代表例です。WASI laneはambient authorityを避け、capability一覧、明示environment、preopened directoryとしてauthorityを渡します。

preopenとは、host directoryをguest namespace内の特定pathへ事前に開き、そのdirectory handleをWASI contextへ与えることです。guestはhost filesystem全体ではなく、そのroot以下へWASI permissionの範囲でaccessします。path stringを渡すだけでなく、host側が開いたcapability resourceを渡す考え方です。

### 9.2 command target contract

`compile_wasi_command_component_impl`は`wasm32_wasip2`、entry model `Command`、build-onlyならhost None、executeならWasmtimeを要求します。target mismatchやinvalid typed contractはpolicy stageで拒否します。

library componentのreactorと違い、commandは`wasi_cli_run().call_run`という一回のentry semanticsを持ちます。Core中間moduleは`_start`をexportしPreview 1 importを持ちますが、最終componentはPreview 2 command interfaceへ変換されます。

<!-- walkthrough -->

### 9.3 walkthrough 43: required capabilityを集合差で求める

optionsのcapabilitiesを`BTreeSet`へ変換し、`WASI_COMMAND_CAPABILITIES`のうち宣言されていないものを集めます。一つでも欠ければ`execution.wasi.capability_denied`で全missing名を返します。

```rust
let declared = options.capabilities.iter().cloned().collect::<BTreeSet<_>>();
let missing = WASI_COMMAND_CAPABILITIES
    .iter()
    .filter(|capability| !declared.contains(**capability))
    .copied()
    .collect::<Vec<_>>();
```

buildするprogramが実際にはrandomを使わなくても、command profile全体が要求するcapabilityを宣言させるのが現行policyです。後段ではactual importsとのreconciliationも行います。粗いcommand baselineと実artifact surfaceの二段検査になります。

<!-- walkthrough -->

### 9.4 walkthrough 44: ambient environmentを拒否する

`options.inherit_environment`がtrueなら、明示env mapの有無にかかわらず`execution.wasi.ambient_environment_denied`を返します。messageは`--env KEY=VALUE`を使うよう案内します。これによりhostのtoken、proxy、locale等が偶然guestへ流れません。

明示environmentは`WasiCtxBuilder::env`でkey/valueを一件ずつ追加し、auditには値ではなくkey一覧だけを`environment_allowlist`として記録します。secret valueをauditへ漏らさず、何を許したかは確認できます。

<!-- walkthrough -->

### 9.5 walkthrough 45: execute時だけpreopen実在を要求する

build-onlyではhost directoryを実際に開かないので`preopen_host`不在でもartifactを作れます。execute modeでは`Some(path)`かつdirectoryでなければ`execution.wasi.preopen_invalid`となります。file pathや存在しないpathは拒否します。

`preopen_guest`はguestから見えるmount pointです。host pathをauditへ直接書かずguest pathを記録するため、build logのhost情報露出を減らします。実行時は`DirPerms::all()`と`FilePerms::all()`を与えるので、preopen root内部では広い権限を持ちます。read-only profileを追加するなら`WasiCommandRunOptions`へpermissionを型付きで追加し、manifest/audit/testも更新する必要があります。

### 9.6 Preview 1 Core moduleを作る

WASI laneは一時的にcore optionsのtargetをunknown-unknownにし、`compile_wasi_command_core_module`を呼びます。内部ではbackend target/tripleにwasip2を使い、WASI command adapter C objectをlinkし、`_start`とmemoryをexportします。surface validatorは限定されたPreview 1 importを確認します。

commentが強調する通り、このPreview 1 importは公開ABIではありません。version固定された`WASI_SNAPSHOT_PREVIEW1_COMMAND_ADAPTER`によって最終componentへ置換されます。中間artifactをそのまま配布対象とみなしません。

```mermaid
flowchart LR
  R["Reml object"] --> CORE["Core module _start"]
  P1["Preview 1 imports"] --> CORE
  CORE --> AD["versioned Preview1→Preview2 adapter"]
  AD --> C["WASI 0.2 command component"]
  C --> REC["actual imports ↔ declared capabilities"]
  REC --> HOST["Wasmtime WASI p2 linker"]
```

<!-- walkthrough -->

### 9.7 walkthrough 46: component surfaceからactual importを取り直す

`ComponentEncoder`へCore moduleとadapter bytesを渡し、validationを有効にしてencodeします。`component_surface`は生成されたbytesをdecodeし、world imports/exportsのnameを集合として得ます。

ここで重要なのは、declared capabilityからexpected importを生成して終わらないことです。実際にできたcomponent metadataを読み戻し、`WasiCapabilityManifest`へ`actual_imports`として入れます。`validate_wasi_capability_manifest`が各importに必要なcapability alternativeを調べ、宣言集合との整合を検査します。

未知interfaceのmappingは空であり、fail closedになります。test `import_capability_mapping_is_fail_closed`はknown random importが`wasi.random`へ対応し、`example:ambient/network`が代替なしになることを確認します。未知importを「たぶんnetwork」と推測して許可することはしません。

### 9.8 capability manifestとartifact manifest

`module.capabilities.json`にはschema、canonical target、entry model、declared capability、actual importsを書きます。`manifest.json`はCore版を更新し、artifact kind `component`、entry `command`、Wasmtime/wit-component/adapter version、core/component/adapter digest、imports/exports/capabilities、component size、fuel/memory/stdout/timeout limitを記録します。

capability manifestはauthority reconciliationに特化し、artifact manifestはprovenance/resourceを含みます。2つのファイルを分けることで、security reviewではcapabilityだけを読みやすくなり、artifact verifierは全体contractを検証できます。重複fieldのcanonicalityを保つため、両方でtarget/entryが一致することを検証するtestやvalidatorが重要になります。

### 9.9 Wasmtime WASI contextの所有関係

execute modeの`WasiCommandState`は`WasiCtx`、`ResourceTable`、`StoreLimits`を所有します。`WasiView::ctx`はctxとtableへのmutable viewを返します。ResourceTableはWASI component resource handleとhost objectの対応を保持します。

`wasmtime_wasi::p2::add_to_linker_sync`を使ってlinkerへ登録し、component importをhost implementationへ結びます。stdinは`MemoryInputPipe`、stdout/stderrはlimit付き`MemoryOutputPipe`です。program argsの先頭には`reml-command`を置き、続いてrequest argsを渡します。環境とpreopenをbuilderへ追加します。

```mermaid
flowchart TD
  OPT["WasiCommandRunOptions"] --> CTX["WasiCtxBuilder"]
  IN["MemoryInputPipe"] --> CTX
  ENV["explicit env"] --> CTX
  PRE["preopened directory"] --> CTX
  CTX --> STATE["WasiCommandState"]
  TABLE["ResourceTable"] --> STATE
  LIMIT["StoreLimits"] --> STATE
  STATE --> STORE["Wasmtime Store"]
  STORE --> CALL["wasi:cli/run.call-run"]
  CALL --> OUT["bounded stdout/stderr"]
```

<!-- walkthrough -->

### 9.10 walkthrough 47: command resultとtrapを分ける

WASI commandの`run` interfaceはouter call errorとinner `Result<(), ()>`を持ちます。outer errorはtrap/host failure、inner `Ok(())`はstatus 0、`Err(())`はcommand status 1へ写します。通常のcommand failureをhost infrastructure errorと区別します。

trapがOutOfFuel、StackOverflow、Interruptならmessageへ`execution.wasm.resource_limit` prefixを付けます。最終error classificationはresource limit、capability mismatch、すでにstableな`execution.wasm.*`、その他の`execution.wasi.command_failed`の順でcodeを選びます。

Core laneではWasmtime errorを`Rejected`にしており、WASIでもerror時は`Rejected`にします。timeoutを共通の`TimedOut`にしていない点はengine間のtaxonomy差です。将来統一する場合、既存consumerとtestsへのcompatibility changeになります。

### 9.11 stdout limitはmemory pipeのcapacityで実現する

`WasiCommandRunOptions.stdout_limit`をstdoutとstderrの両MemoryOutputPipeへ使います。manifestのlimit名は`stdout_bytes`の1つですが、実装上はstderrも同じlimitです。文書上の表記から「stdoutだけ」と誤読しないようにします。

出力がlimitを超えたときの具体的なerror semanticsはMemoryOutputPipe/Wasmtime WASI versionに依存します。現コードは最終error stringを一般的なcommand failureへ分類する可能性があります。stableな`execution.wasi.output_limit`が必要なら、host pipe errorを構造的に識別し、testを追加すべきです。

### 9.12 fuel、memory、epochの値

WASI commandはfuel 20,000,000、memory 64 MiB、default timeout 30秒を使います。Core private entryのfuel 10,000,000より大きい値です。adapterとWASI interface callのoverheadを含むためですが、source commentに定量的な根拠はありません。これを性能保証値やsecurity証明値として扱いません。

deadline threadはCore laneと同じchannel cancellation patternを使います。callが先に終わればsendしてthreadを起こし、timeoutならengine epochをincrementします。threadをjoinするため、outcomeを返す時点でdeadline workerが残りません。

### 9.13 command capability testの限界

`reconciliation_rejects_missing_capability`はfilesystem importを持つmanifestと空のdeclared集合を作り、validatorがerrorになることを確認します。これはpure contract testであり、実componentをbuildしてfilesystem accessを試すtestではありません。

execution crate全suiteにはCore/Component/WASIのvalidatorやtyped invocationを覆うunitがありますが、外部LLVM toolchainを通るsource-to-command end-to-endは環境依存で未確認です。またpreopen escape、symlink、permission matrix、large output、timeout raceの網羅testはこの2つのunitにはありません。Wasmtime自身の保証へ依存する部分とReml glueの保証を分けて読みます。

### 9.14 WASIを「安全だから許可不要」と考えない

Wasm memory isolationがあっても、hostがfilesystem/network importを結べば外界へ作用できます。WASIは権限を型付きinterface/resourceとして明示しやすくしますが、自動的にleast privilegeを選ぶわけではありません。現行command laneは必要capability集合、明示的なenv、preopenを要求し、actual importと照合することでleast-ambientな形へ近づけます。

反例は、component importを見ず「Wasmなのでsandbox済み」としてhost linkerへ全WASI interfaceを登録し、host rootをpreopenする実装です。Remlはhost linker自体にはWASI p2を登録しますが、contextへ与えるenvironment/directoryをrequest policyで制限し、manifestへ残します。

<a id="execution-supporting-services"></a>

## 10　専用binaryと周辺serviceをexecution経路へ接続する

### 10.1 libraryとprocess protocolの境界

execution crateはlibrary APIだけでなく複数のbinaryを持ちます。binaryは単なるdemoではありません。process isolation、JSON artifact、DAP framing、benchmarkといった、libraryだけでは表せない境界を提供します。

`reml_execution_aot`はplan file、outcome file、compiler versionを引数に取り、plan JSONをdecodeして`run_aot_lane`を呼びます。outcomeは直接destinationへ書かず、`.json.tmp`へwriteしてrenameします。consumerが途中まで書かれたJSONを読まないためのpublish patternです。

binary自身のprocess exitはoutcomeの全taxonomyをそのまま表しません。`outcome.exit_status != Some(0)`ならbinaryは1で終了します。詳細はoutcome JSONにあります。shellは粗いsuccess/failureを、toolはstructured fileを読む二重interfaceとなります。

<!-- walkthrough -->

### 10.2 walkthrough 48: malformed planとexecution rejectionを分ける

plan path欠落、extra arg、read/decode failureはusage/process protocolのerrorでexit 2となり、outcome JSONを作りません。一方、decode済みplanのcompatibility mismatchやstage failureは`ExecutionOutcome`としてfileへ書きます。input envelopeが読めない失敗と、execution attemptの失敗を分けています。

これらを一律にoutcomeにしない理由は、plan自体がないとengine/profile/target等の必須fieldを信頼して結果型を構築できないからです。dedicated service化するならprotocol-level error envelopeを別schemaで追加する選択肢があります。

### 10.3 ORC executorのexit 125 protocol

`reml_orc_executor`は内部sanitation markerを最初にenvironmentから除去します。`--self-check`、optional `--lazy`、複数の`--allow-symbol`、separator `--`、module path、entry、program argsをparseします。

request shape不正、IR read failure、materialization failureはexit 125を使い、stderrへstable prefixを出します。programが正常にstatus 125を返す可能性と衝突し得ますが、parentはstderr prefixと組み合わせてmaterialization failureを識別します。protocolを変更するなら専用JSON pipeへ移す方が曖昧さを減らせます。

### 10.4 MIR DAPはdebug stateをprocess protocolへ投影する

`reml_mir_dap`はDebug Adapter Protocolの`Content-Length` framingを読み、initialize、launch、breakpoint、step等をMIR debug controllerへ接続します。V09のbreakpoint/trace stateをeditor processから操作する境界です。

integration test `initializeとunsupported_requestをpanicせず処理する`はfixture MIRでbinaryを起動し、initialize応答とunsupported request errorを確認します。全DAP lifecycle、concurrent event、source breakpoint resolutionを網羅するtestではありません。本巻ではengine adapterへの接続だけを扱い、LSP/DAP protocol全体の説明はV05/V09参照とします。

### 10.5 project contextはcache inputの手前にある

`project.rs::load_project_build_context`は開始pathから`reml.toml`を上へ探索し、entryをcanonicalizeし、workspace root外へ出ないことを確認します。dependenciesがあればlock fileを要求し、宣言requirement集合とlock package集合が一致するか検査します。最後にmanifest/lock digestを返します。

このdigestはcompile cache fingerprintへproject fileとしても入ります。project resolverが古いlockを拒否することで、「manifestは新しいがcacheは古いlock artifactを使う」状態を前段で防ぎます。

entry pathの`canonicalize`と`starts_with(canonical_root)`は`../`だけでなくsymlinkによるworkspace escapeも検出する意図があります。ただしplatform path case semanticsやTOCTOU、検査後のsymlink置換まで完全に封じるOS sandboxではありません。

### 10.6 filesystem transactionという反復パターン

project creation、dependency manifest+lock更新、target profile sync、toolchain install、native artifact、outcome JSON、cache publishには、temporary pathへ準備してrenameするパターンが繰り返し現れます。これはexecution crate全体の設計語彙です。

```mermaid
flowchart LR
  V["validate all inputs"] --> P["prepare .next"]
  P --> H["hash/schema/surface verification"]
  H --> B["backup previous if needed"]
  B --> C["rename .next → canonical"]
  C --> R["remove backup / marker complete"]
  C -->|failure| RB["rollback previous"]
```

すべてが同じ強さのtransactionではありません。manifestとlockの二file更新は途中失敗時に両方をrestoreします。outcome JSONは一fileのrenameだけです。cacheはkey lockとcomplete markerを持ちます。共通helperへ抽象化するときは、この差を消してはいけません。

### 10.7 target resolverのprecedence

`resolve_target_selector`はcanonical target、explicit target JSON、named profileを区別します。named profileのIDはI/O前に`valid_profile_id`で検査し、path traversalを拒否します。探索順はworkspace `.reml/targets`、legacy `profiles`、`REML_TARGET_PROFILE_PATH`、toolchain home `profiles`です。

<!-- walkthrough -->

### 現行補足――2026-08-24 RTDTIH実装同期

public CLIは`reml test --engine mir --report json`から`reml.test-report/1`を生成し、source check、harness受理、main実行、operation/assertion件数、program exitを分離します。正常終了の`termination`正準語彙は`exited`です。LSPのstable surfaceは`reml lsp --stdio`だけで、余分な引数をexit 2で拒否し、stdioをfrontend serverへ委譲します。process試験はinitializeからshutdown/exitまでを外部プロセスとして通します。

### 現行補足――RDEPETH追補: 拡張routeのpreflightと固定pipeline {#rdepeth-v10-extension-routes}

公開routeはfrontend check、MIR lower、preflight、execute、outcomeを別段階に記録します。WASM Plugin.invokeとsequential Conductorは選定MIR経路でsupported、native pluginとConductor AOTは構造化unsupportedです。V13-B005はclean/installedの同一sourceをnative固定pipelineで実行し、終了値1/0を観測します。owner unit testや型受理を別engineへ外挿しません。

### 現行補足――RPDEH現行版追補

主`reml` dispatcherには`architecture check`、`measure`、`release verify`が追加されました。実装入口は`tools/reml/src/main.rs`の`run_architecture_command`、`run_measure_command`、`run_release_command`です。architectureとreleaseは0=pass、1=判定不合格、2=入力/利用誤りを分けます。選定fixtureはMIR/AOTで成功しましたが、LLVM JITは当該buildで`orc-jit`機能が無効です。AOT成功をproduction serviceへ一般化しません。

### 10.8 walkthrough 49: project local profileがinstalled profileに勝つ

同じ`edge` IDをworkspace current directoryとlegacy/profile pathに置くtestでは、`.reml/targets/edge.json`が選ばれます。`ResolvedTarget.source`へ実pathを残すため、なぜそのtargetになったか追跡できます。

explicit JSONとnamed profileは同じ`load_profile`を通り、schema/field validationを共有します。namedではrequested IDとdocument IDも照合します。file名だけ正しく中身が別profileという状態を拒否します。

target profileがcapabilitiesを持つ場合、CLIはそれをexecution requestへ反映する必要があります。resolver単体はengineを起動しないため、precedence test成功だけでcapability policyのend-to-end適用を証明しません。

### 10.9 toolchain installerはdownload後でなくdownload前から検証する

`toolchain.rs::install_toolchain`はmanifest sourceをfetchし、UTF-8/TOML parse、signature、allowed capabilityを検査します。その後各artifactのrelative pathを検証してfetchし、SHA-256一致を確認します。全downloadをmemory上の`downloaded`へ集めてからtransaction directoryへ書きます。

path validatorはabsolute path、parent component等を拒否し、manifestがtoolchain root外へ書かないようにします。signature payloadはfieldをcanonicalな順序で組み立て、Ed25519 public keyで検証します。allowed capabilityはinstall request側policyとmanifest要求の集合比較です。

<!-- walkthrough -->

### 10.10 walkthrough 50: toolchain install rollback

destinationとprofileを直接書かず、`.next-<pid>`へartifactを配置します。既存destinationがあればbackupし、profile documentもtransactionalに更新します。hash mismatchやsignature failureならcommit前なのでcanonical installationを触りません。CLI shell integrationはHTTP hash、signature、capability、rollbackをloopback fixtureで確認します。

network fetchはloopback/HTTP policy等をsourceで確認する必要があり、一般Internet package managerとして完成しているとは主張しません。本巻の焦点は、実行toolchainがtarget profileとartifact integrityを伴ってinstallされる境界です。

### 10.11 registry publishは実行artifactの外部境界

`registry.rs`はpublish transportをloopback HTTPへ限定し、token、署名、idempotency receipt、transactional file writeを扱います。これはcompile/run engineそのものではありませんが、検証済みartifactを外へ出す最後の境界です。

dry-runはoffline/read-onlyであるべきで、loopback publishは同じrequestを再送しても同じreceiptへ収束します。tokenやsecretはlog/auditでredactします。CLI shell testはこのbehaviorを確認しますが、remote TLS registry、retry storm、distributed idempotencyまでは未確認です。

### 10.12 `reml` CLIはoptionをcontractへ変換する

2639行の`src/bin/reml.rs`はcommand surface、共通option、project/target/toolchain/plugin、build/run/test/fmt/check等をdispatchします。本巻で重要なのは、`--engine`、profile、target selector、timeout、environment、capability、required feature、MIR debug/resource、JIT isolation/materializationを各options structへ変換する接点です。

CLI文字列を直接engine関数のif文へ撒かず、`CompileRunOptions`、`MirRunOptions`、`LliOptions`、`OrcOptions`、`WasiCommandRunOptions`へ集約します。これによりlibrary testでCLIなしにpolicyを検査できます。一方、CLI parserが値を誤ってmapしてもlibrary testでは検出されないため、`reml_cli_shell.rs`のintegrationが必要になります。

### 10.13 engineを追加するときのdispatch checklist

新engineを追加するなら、少なくともcontractsのengine ID/feature requirements、CLI parse/help/completion、options DTO、target/profile/capability preflight、artifact/engine adapter、outcome taxonomy、audit/timing、tests、documentationを更新します。単にmatch armを一個増やすだけではありません。

特にbuild commandとrun commandは許すprofile/ambient environmentが違います。CLI test `build_defaults_to_aot_and_rejects_ambient_environment`、`build_and_run_profiles_are_context_specific`はcontext policyを固定します。共通option parserへ寄せすぎてcommandごとの差を失わないようにします。

## 11　テストを「通った件数」ではなく保証の地図として読む

### 11.1 test群の層

execution crateのdefault suiteはlibrary unit、各binary unit、MIR DAP integration、CLI shell integrationに分かれます。unitはpure validatorやtemporary filesystem/process fixtureを細かく検証し、integrationは実binary protocolを検証します。

重要なのは件数を足すだけでなく、feature/cfgで実行されないtestを識別することです。ORC in-process bridge testsには`#[cfg(feature = "orc-jit")]`が付いており、default suiteではcompile/runされません。Core/ComponentのWAT/Wasmtime testには、外部LLVM tool不要で実行できるものがあります。CLI shell testはfake internal toolやloopback serverを使い、production toolchainそのものを起動しない場合があります。

```mermaid
flowchart TD
  U["pure/unit"] --> P["parser/policy/state invariant"]
  F["filesystem/process fixture"] --> T["transaction/timeout/protocol"]
  W["WAT + Wasmtime"] --> S["Wasm surface/resource/component ABI"]
  C["CLI shell"] --> D["option dispatch/management behavior"]
  G["feature-gated ORC"] --> O["C++ bridge lifecycle"]
  E["external end-to-end"] --> X["real LLVM/Wasm/native artifacts"]
```

本巻のcurrent verificationでは上四層のdefault suiteを再実行します。feature-gated ORCとexternal end-to-endは未確認のまま区別します。

### 11.2 common AOT tests

`aot_laneは共通outcomeへstdoutと全stage時間を保存する`は正しい四stageとprogramをshell fixtureで実行し、stdout/timingを確認します。`version不一致時は一段も実行しない`と`stage順序を変更するとfail_closedになる`はpreflight orderingを固定します。

`frontend失敗時は後続stageを起動しない`は短絡、`programの非zero終了をcompiler失敗と区別する`はtermination taxonomy、`program_timeoutを独立した終了種別にする`はdeadline、`program_signal終了をexit_codeと区別する`はUnix statusを確認します。`program環境は既定で明示値だけを渡す`はambient env policyをカバーします。

これらはAOT laneのfake commandを使うため、実frontend/backend/llc/linkerの正しさを保証しません。その代わりorchestratorのbranchを安定・高速に検証します。

### 11.3 cache tests

`cache_publishはcomplete_marker後だけvisibleになる`は公開点、`fingerprintは入力またはabi変更で変わる`はkey sensitivity、`concurrent_publishは同じcomplete_entryへ収束する`はlock、`size_policyは古いentryからpruneする`はevictionを確認します。

fingerprint testが確認するfield以外も全てkeyへ効くかは、serialize whole structという実装から推論できるが、field追加時に`serde(skip)`等を使えば変わります。新field追加ではexplicit mutation testを増やすべきです。

### 11.4 JIT tests

LLI testsはversion parser、stderr classification、wrong major early rejectionをカバーします。ORC default testsはexecutor health schema、symbol allowlist、pure runtime symbols、macOS environment、entry ABI、panic classification、native symbol policyをカバーします。

`trivial_moduleをin_process実行する`、100 request resource tracker、session generation、plugin bootstrapはfeature gateを確認します。test sourceがあるだけではcurrent pass件数に含めません。CIにLLVM 19/runtime artifact jobを設けたとき初めて継続的証拠になります。

### 11.5 Wasm/Component/WASI tests

Core testsはmissing entry、minimal entry、import/SIMD、resource trap、tool major parse、oversized memory、portable runtime RC、explicit public exportをカバーします。Component testsはscalar world、expected canonical signature、aggregate round tripを確認します。WASI testsはunknown import mappingとmissing capability rejectionを確認します。

surface validator testsは敵対的なbytes fuzzではありません。wasmparser自体がvalidationを行うが、Remlのallowlist collectorについて、duplicate section、large name、custom section等のresource/adversarial casesを追加できます。artifact manifest read/writeのschema mutation testはcontracts側のcoverageも参照します。

### 11.6 CLI shell tests

CLI shell 22件はhelp/version、command manifest、planned/unknown、completion、project new/add、redacted audit、invalid option、LSP projection、profile/target source、ambient environment、plugin/capability protocol、fmt/check、SARIF、test/JUnit、target/toolchain/publishを広くカバーします。

広いが、各engineの全option組合せをCartesian productで試すものではありません。たとえばWASI preopen permission matrixやORC eager/lazy x isolation x environmentの全組合せはlibrary testへ分割する方が現実的です。

### 11.7 test failureを読む順序

execution testが失敗したら、まずどの層かを特定します。pure validatorならcontract change、filesystem fixtureならplatform/path semantic、process fixtureならshell/signal、WAT testならWasmtime/wasmparser version、CLI shellならdispatchまたはfixture protocol、feature ORCならexternal LLVM/link requirementを疑います。

いきなりexpected stringを更新してはいけません。stable diagnostic codeが変わったのか、messageだけか、terminationが変わったのかをoutcome全体で比較します。cache/transaction testではcanonical pathに半完成物が残っていないかも確認します。

### 現行補足――2026-08-23追補――testからrunへの到達性

`reml test --engine mir`はprelink受理だけでpassにせず、`main_executed`、termination、exit status、`operation_count`をreportします。未対応操作は利用者fixtureのfailure、registry/artifact不整合はtoolchain errorとして終了コードも分けます。fixed pipeline、direct runtime、public MIR、AOT/JIT/Wasmは別列でcloseし、一つのlaneの成功を別laneへ外挿しません。

### 現行補足――RFCPEH現行版追補: test outcome分類と環境転送

<!-- book-anchor:rfcpeh-v10-test-outcome-taxonomy -->

`reml test`は実行結果を原因別に分けます。runtime authorityの拒否は`capability_denied`、実行中に見つかったMIR値・型契約違反は`engine_error`、runner起動や報告読込の障害だけを`infrastructure_error`とします。前二者を同じ基盤障害へ畳むと、利用者が能力を追加すべきか、compiler実装を修正すべきか判断できません。

`--env KEY=VALUE`はtest runnerから子の`reml run`へ転送され、再現commandにも残ります。environment capabilityは値の読取権限、`--env`は読取対象の明示入力であり役割が違います。JUnitでは能力拒否をfailure、engine contract違反をerrorとして投影します。

<!-- racpeh-current-edition-20260825 -->

## 12　変更シナリオから依存契約を逆算する

### 12.1 scenario A: AOT stageを追加する

たとえばlink前に`optimize_object`を加えるとします。`AOT_STAGE_ORDER`、`build_plan`、`stage_failure_code`、timing/audit consumer、plan JSON producer、unit fixtureを更新します。cache fingerprintへoptimizer binary/version/flagを入れなければ、旧artifactと新pipeline artifactが同じkeyになります。native build transactionとWasm laneへ同stageが必要かも別に判断します。

安全な手順としては、まずcontractとしてstage名と順序を追加し、old planが明示拒否されるcompatibility方針を決めます。次にartifact pathとtoolchain discovery、failure codeを実装し、success/timeout/nonzero/launch failure testを追加します。最後にCLI/manifest/解説を更新します。

### 12.2 scenario B: cache keyへ新しいcodegen optionを入れる

vectorization levelをoptionsへ追加したとします。command argsだけ変えてfingerprintへ入れ忘れるとincorrect hitになります。`CompileCacheFingerprint`へfieldを追加し、canonical serialization、test mutation、manifest/debug outputを更新します。既存cache keyが全missになることはcorrectness上安全だが、diskに旧entryが残るのでprune/version namespace policyも考えます。

秘密値をcompile environmentへ入れる場合、fingerprint JSONやdebug logへraw secretを保持する危険があります。codegenへ本当に影響するならdigest化/identity化し、audit redactionとreproducibilityを設計します。

### 12.3 scenario C: ORC native symbolを追加する

contractsの`jit_runtime_symbols`へ無条件追加する前に、そのsymbolがpure runtime baselineか、capabilityで明示許可すべきnative/ffiかを決めます。後者なら`allowed_symbols`とcapabilityの二重gateを維持します。C/C++/Rust export ABI、link/build script archive filter、executor environment、entry/test fixtureも確認します。

symbol名だけ許してsignatureを検査しない現行preflightでは、間違ったdeclarationがnative UBを起こし得ます。重要symbol追加時はLLVM IR declaration typeの検査を強化する機会になります。

### 12.4 scenario D: ORCをparallel session化する

`OrcSession`自体のSend/Sync、C++ LLJIT thread safety、generation counter、tracker vector、current process symbol generatorを監査します。common `command_output`のglobal signal forward atomicもparallel child監督に適しません。単にmutexでsessionを囲めば性能目的を損なう可能性があります。

failure transactionでは各requestのJITDylibを独立させ、lookup failureが他generationを汚さないこと、destroyとrunning callが競合しないことをtestします。benchmarkはthroughputだけでなくpeak RSSとcleanup後stateを測ります。

### 12.5 scenario E: Core WasmへSIMDを許可する

`WasmFeatures`へSIMDを加えるだけでは不十分です。backend/llcがどのinstructionを出すか、target contract/cpu feature、portable runtime、host Wasmtime support、artifact manifestへfeatureを記録するかを決めます。cache keyにもWasm feature setが必要になります。

既存の`validator_rejects_imports_and_simd_outside_initial_allowlist`は期待を二分し、import拒否を維持しつつSIMD受理testを追加します。resource/fuelのinstruction costやdeterminismへの影響も評価します。

### 12.6 scenario F: Componentへ新しいpublic型を加える

たとえばtupleまたはresource handleを公開するなら、frontend typed/MIR表現、`validate_public_component_type`、WIT world、Reml→WIT name/type mapping、component adapter C export、wasm-ld export、renamer、canonical ABI conformance、Wasmtime invocation、manifest surfaceを更新します。

resource handleはscalar/aggregate echoとは異なり、lifetime/ownership/dropを持ちます。ResourceTable相当のguest/host handle managementが必要であり、単なるi32として通してはいけません。別のL4安全境界として設計すべきです。

### 12.7 scenario G: WASIをread-only filesystemへする

capabilityを`wasi.filesystem.read`等へ細分化し、contractsのimport mappingとmanifest validatorを更新します。`preopened_dir`の`DirPerms`/`FilePerms`をread-onlyにし、CLI option/profile、audit、artifact manifestへpermissionを記録します。

testはread successだけでなくcreate/write/remove/rename failure、symlink、nested pathを確認します。host directoryが不変だったこともfixtureで検証します。capability名だけ細分化してhostに`all()`を渡し続ければ、宣言と実authorityが一致しません。

### 12.8 scenario H: output limitのstable diagnosticを作る

MemoryOutputPipeのlimit超過errorを構造的に捕捉できるか依存APIを確認し、`execution.wasi.output_limit`を追加します。stdout/stderrのどちらか、切り捨てbytesを返すか、terminationをRejected/TimedOut/Exitedのどれにするかを決めます。manifestの`stdout_bytes`という名称がstderrも含むなら、`output_bytes_per_stream`等へschema migrationします。

small exact limit、just over、multibyte UTF-8 boundary、stdout/stderr同時出力をtestします。lossy UTF-8 projection前のbyte limitであることを文書化します。

## 13　デバッグのためのsource-reading recipe

### 13.1 「動かない」を五段階に切る

実行失敗を調べるとき、まずoutcomeのtermination、最初のdiagnostic code/stage、timingsの最後、auditの最後、raw stderrを順に見ます。これでpreflight、compile、artifact validation、launch、program executionのどこで失敗したかを絞り込みます。

`Rejected`かつtimingsが空なら、compatibility/target/capability/source等のpreflightが有力です。timingsがfrontendまでならfrontend、linkまでのauditがあるのにprogram resultがないならlaunch/execute、Wasm surface event後ならmanifest/Wasmtimeを疑います。cache hitならcompile stageがないのが正常で、key/statusを確認します。

### 13.2 target mismatchの追い方

CLI target selectorのsource、resolved canonical target、typed target contract、engine laneのexpected targetを並べます。native共通policyへWasm typed contractを渡すとpipeline unavailableになる一方、Core/WASI専用laneはそれぞれcanonical targetを要求します。message stringだけでなくどのfunctionがcontractを作ったかを見ます。

### 13.3 cacheの追い方

fingerprint inputsをrole/path/digest順に比較し、compiler/runtime ABI、stdlib、option、environment identityを確認します。entryにcomplete marker、manifest、executableが揃っているか、lock/stagingが残っているかを見ます。cache directoryを手動削除して症状が消えても、key omission bugを直した証拠にはなりません。

### 13.4 JITの追い方

LLIならversion timing、frontend/backend、jit_execute stderrを分けます。ORC executorならself-check schema/feature、environment isolation、IR declaration allowlist、entry ABI、exit 125 prefix、signalを確認します。in-processでだけ壊れるならambient environment、allocator、runtime symbol collision、UBを疑います。

### 13.5 Wasmの追い方

toolchain versions、各stage audit、surface imports/exports、manifest digests、Wasmtime trap codeを順に見ます。ComponentならWIT digestとdecoded exports、WASIならcapability manifestのactual importsとdeclared set、preopen/env/output/resource limitを追加で見ます。

## 13A　outcomeから逆向きにsourceを読む実戦診断

ここまでの説明はrequestからoutcomeへ順方向に進みました。実際の保守では、利用者が持ってくるのは一個のoutcome JSONと「動かなかった」という報告です。ここではfieldを手掛かりに、どのsource branchへ戻るかを具体的に読みます。

### 13A.1 case 1: `Rejected`、timings空、`execution.target.not_host`

この組合せではcompiler processはまだ起動していません。`validate_execution_policy`のhost判定へ直接戻ります。最初にrequestの`target`が`native`か、現在のhostのarch/OS substringを含むかを見ます。typed `target_contract`があるなら、そのcanonical targetとの一致を先に確認します。

たとえばmacOS aarch64 hostでtargetが`x86_64-unknown-linux-gnu`なら、archもOSも一致しません。cross compile artifactをbuildすることと、そのartifactを現在のhostでrunすることを混同したrequestです。修正は`target=native`へ勝手にfallbackすることではなく、build-only laneを選ぶか、適切なremote/target runnerを用意することです。

`timings`が空という事実は、toolchain versionやfrontend errorを調べる優先度が低いことを示します。stderrに偶然古いcompiler messageが残っていても、current outcomeの経路とは限りません。structured stageを正本にします。

### 13A.2 case 2: `InternalFailure`、last timing `frontend`

AOTならdiagnostic codeが`execution.aot.frontend_failed`、JITなら`execution.jit.frontend_failed`になり得ます。両方ともfrontend processですが、callerのstage wrapperが違うためcode familyが違います。

まずraw stderrとsource path、frontend argsを確認します。AOTの`build_plan`とLLI/ORCの`frontend_args`は、`--experimental-effects`挿入の実装をそれぞれ持ちます。片方だけ失敗するならoption propagationの差を疑います。MIR laneも独自にargsを組みます。重複helperの変更漏れは典型的な不整合です。

```rust
fn frontend_args(experimental_effects: bool,
                 mir: String,
                 source: String) -> Vec<String> {
    let mut args = vec!["--output".into(), "json".into()];
    if experimental_effects {
        args.push("--experimental-effects".into());
    }
    args.extend(["--emit-mir".into(), mir, source]);
    args
}
```

上の小関数を共通化すれば重複は減りますが、Core Wasmのfrontend commandは現状experimental effectsを追加していません。共通化時にWasm laneのpolicyを無意識に変えないよう、lane別の期待testを先に書きます。

### 13A.3 case 3: cache `Hit`なのにprogram behaviorが古い

最初にkey materialを疑います。source digestだけでなくdependency、project manifest/lock、frontend/backend/runtime artifact、stdlib revision、plugin identity、compile environment、experimental effects、target/optimizationを比較します。program argsやruntime environmentはcompile resultを変えないため通常cache keyではなくrequest実行部分にあります。

次の抜粋はcompile environmentへexperimental effectsを明示的に追加する箇所です。

```rust
let mut compile_environment = options.environment
    .iter()
    .map(|(key, value)| (key.clone(), value.clone()))
    .collect::<Vec<_>>();
compile_environment.push((
    "reml.compile.experimental_effects".into(),
    options.experimental_effects.to_string(),
));
compile_environment.sort();
```

実行用environmentのすべてをcompile keyへ入れているため、codegenへ影響しないruntime-onlyの値でもmissを増やす可能性があります。一方、environment経由でfrontend/backend behaviorが変わるならcorrectnessに必要です。compile/runtime environmentを型で分離する改善は、秘密値のredactionとhit率の両方に関係します。

complete entryのexecutableを手動で上書きした場合、lookupが毎回artifact digestを再検証するかをsourceで確認します。fingerprintが正しくてもcache storage corruptionは別問題です。「keyが同じだからbytesも正しい」はpublish時の不変条件で、外部改変まで自動防御するとは限りません。

### 13A.4 case 4: ORCで`symbol_denied`

diagnostic messageにrejected symbol一覧があります。LLVM IRの`declare`を開き、そのsymbolがReml runtimeの正準surfaceか、plugin bootstrapか、利用者が要求したnative/ffiかを分類します。

正準runtime symbolのはずならcontractsの`jit_runtime_symbols`とbackend emissionがずれています。native functionならCLIのcapabilityと`--allow-symbol`の両方が必要で、ABI/hash/path policyが十分か検討します。未知symbolをその場しのぎでallowlistへ足すと、current processの同名functionへ結び付くため危険です。

IRが次のように改行/attributeを持ちtext scannerが取りこぼす場合、拒否されるより危険なのは「宣言を認識せず、後段lookupが解決してしまう」可能性です。現実のLLVM printer outputでscannerが全declareを拾うことをfixtureで固定します。

```llvm
declare i64 @reml_runtime_clock_now(i32)
declare ptr @"plugin.entry"(ptr)

define i32 @main(i32 %argc, ptr %argv) {
  ret i32 0
}
```

### 13A.5 case 5: ORC executorだけ`executor_unavailable`

`jit_preflight` timingとstderr detailを読みます。binary path不存在、2秒timeout、nonzero、invalid JSON、schema mismatch、`orc_jit=false`のいずれかです。parent/library versionとexecutor artifact versionが違う場合、同じfile nameでもhealth schemaが不一致になります。

default buildのfeature無効executorなら、意図通りexit 125を返します。修正はerrorを握り潰してin-processへfallbackすることではありません。利用者がexecutor isolationを選んだなら、隔離なしで実行するのはsecurity semanticの変更です。feature有効artifactをbuild/installし、runtime archive条件を満たします。

macOSでself-checkは通るがprogramだけ壊れる場合、sanitized environmentがparentからexecutorへ渡り、内部markerがprogram call前に除去される順を確認します。`inherit_environment=true`ではsanitation branchが違うため、再現requestのenvironment policyを記録します。

### 13A.6 case 6: Core Wasm `validation_failed`

auditにlink stage completionがあり、validate timingがないか失敗しているなら、生成された`module.wasm`を`wasm-tools`相当で調べる前に、Remlの`validate_surface`が何を許すかを確認します。messageがundeclared imports、missing entry、undeclared exports、feature validationのいずれかによって、修正ownerが変わります。

undeclared importなら、backend/runtimeが新しいhost functionを要求した可能性があります。Core reactorをimport-freeに保つなら、portable runtime内へ実装します。WASI serviceが必要なら、Core laneではなくWASI component laneへroutingします。単にallowed importsへ追加すると、target contractを変更することになります。

missing entryならlinker export flag、runtime adapter、backend symbol namingを追います。undeclared exportならMIR public visibility抽出かlink flagsを追います。SIMD/featureならtarget feature policy、cache、manifestまで変更します。

### 13A.7 case 7: Component `failed`、WIT export missing

Core manifestのexports、`public_component_export_names`の結果、Reml→WIT name mapping、renamed Core export、WIT world expected exports、decode後のcomponent exportsを順に並べます。名前が変わる段階が多いので、最終messageだけを見てadapterを直しません。

たとえば、Remlの`echo_value`はMIR public、Coreの`echo_value`、WITの`echo-value`、canonical Core exportの`cm32p2||echo-value`、component exportの`echo-value`になります。aggregate特別helperならCore名が`reml_component_echo_record`のように変わります。各段階を表にすると、不一致のownerが見えます。

```text
Reml/MIR name      echo_value
Core logical       echo_value
WIT name           echo-value
Canonical export   cm32p2||echo-value
Component export   echo-value
```

WIT digestが期待と違う場合、別のcheckout/package directoryを参照していないか確認します。component bytesだけを配布しても、manifest provenanceがあればsource WITを特定できます。

### 13A.8 case 8: WASI `capability_mismatch`

`module.capabilities.json`のactual importsを一件ずつcontractsのmappingへ通し、declared alternativesのどれが欠けているかを確認します。required command capabilitiesの前段を通ったのに後段で失敗したなら、adapter/toolchain updateで新しいactual importが増えた可能性があります。

宣言を自動追加して通す前に、そのauthorityを利用者が意図したものか確認します。artifactがfilesystem importを持つなら、preopenとpermission policyが必要です。network importなら、現在のcommand profileがnetworkを許す設計かを再評価します。capability reconciliationの目的はbuildを通すことではなく、生成されたartifactと宣言の差を可視化して承認点を作ることです。

### 13A.9 case 9: timeoutがengineごとに違う

AOTのprogram timeoutでは、`command_output`がprocess groupをkillし、`TimedOut`を返します。LLI/ORC executorも同じhelperを使います。MIRのbudget exhaustedは、adapterが`TimedOut`へ写します。Core/WASI Wasmtimeはepoch interruptをerrorとして受け取り、現状ではRejected/resource diagnosticへ写す場合があります。

したがって上位CLIが`termination == TimedOut`だけをretry対象にすると、Wasm resource timeoutを見逃します。stable diagnostic code `execution.wasm.resource_limit`も見る必要があります。将来taxonomyを統一するなら、既存JSON consumerのmigrationを行います。

timeout後のcleanupも異なります。child processはkill/wait、MIRはinterpreter result、Wasmtimeはdeadline threadのcancel/joinです。一方、ORC in-processにはhard process killがありません。in-process native codeがinterrupt不能ならparentごと固まる可能性があり、timeout要求にはexecutor isolationが適します。

### 13A.10 case 10: program status 1とinternal failure 1

shellで見えるexit 1だけでは両者を区別できません。AOT programのstatus 1はoutcomeが`Exited/Some(1)`となり、dedicated AOT wrapperも1で終了します。frontend processのstatus 1はoutcomeが`InternalFailure`で、wrapperも1です。ORCのprogram panicは`Exited`とprogram diagnosticになり、materializationはexit 125 protocolから`InternalFailure`になります。

自動化ではwrapper exitだけでなくoutcome JSONを読みます。特にtest runnerは、program failureをtest failureとして数え、compiler internal failureをinfrastructure errorとして別に表示する必要があります。

## 13B　主要structをfield単位で読む

### 13B.1 `CompileRunOptions`の三分類

fieldを列挙するのではなく、compile semantics、run semantics、artifact policyに分けます。

compile semanticsは、source、compiler version、target、optimization、dependencies、stdlib revision、plugin identities、CPU features、sanitizer、experimental effectsです。これらは生成されるbytesやcompatibilityへ影響し、原則としてcache key materialになります。

run semanticsは、program args、environment、capabilities、required features、inherit environment、program timeoutです。ただし、capability/environmentがcompile loweringにも影響する現在の設計では境界が完全ではありません。stage timeoutはcompiler processの監督に属します。

artifact policyは、keep artifacts、cache directoryです。成果物を残したり再利用したりしてもprogramの意味論を変えないのが理想であり、debug profile限定やpublish failureをnonfatalとするpolicyにつながります。

この分類を使うと、新しいfieldをどこへ入れるか判断しやすくなります。生成bytesへ影響するのにrun-onlyとして扱えばcache bugに、secret run inputをcompile keyへ入れれば漏洩やhit率の問題に、artifact policyがterminationを変えれば観測semanticの問題になります。

### 13B.2 `ExecutionOutcome`の不変条件

全組合せを型が禁止しているわけではないため、producerが不変条件を守ります。

- `Signaled`ならsignalがSomeで、通常exit statusはNone。
- `TimedOut`ならtimeoutを示すdiagnostic/stageがある。
- `Rejected`なら副作用の範囲をaudit/timingから説明できる。
- `cache_status=Hit`ならcache keyがSome。
- artifact directoryがSomeならconsumerが読めるretained pathである。
- timing stageは実際に開始した処理だけを含む。
- audit `stage_completed`は成功したstageだけを含む。

現行のproducerすべてが形式的validatorを通すわけではありません。新しいengineを追加する際は、property testまたは`ExecutionOutcome::validate`相当をcontractsへ追加すると、矛盾した組合せを早く見つけられます。

### 13B.3 `WasmArtifactManifest`の不変条件

target contract、artifact kind、entry model、imports/exports、capabilities、limits、digestsは独立ではなく相関します。Core unknown-unknown reactorはimport-freeであり、WASI command componentはcapability manifestとactual importsを持ちます。validation passedがtrueならsurface検査済みであり、size/digestは最終artifact bytesに一致すべきです。

manifestを書いた後にartifactを変更すれば、不変条件は壊れます。publish directoryをimmutableにするか、consumerがread時にdigest/sizeを再検証する必要があります。write-time validateはstorage後の改変を検出しません。

### 13B.4 `OrcOptions`の組合せ制約

`isolation=InProcess`ならexplicit environmentが空かつinheritがtrueとなり、Executorなら明示的なenvironmentを使えます。allowed symbolがあればnative/ffi capability、pluginならbootstrap追加となり、dynamic libraryは常に拒否、JIT capabilityは必須、Const profileはcommon policyでJITを拒否します。

これらはstruct typeだけでは表現されず、`run_orc`と`policy_symbols`に分散しています。builder/typestateでvalid optionsだけを作る案もありますが、CLI/JSON inputはどのみちruntime validationが必要です。重要なのは、一箇所のvalidation orderとdiagnosticを正本にすることです。

### 13B.5 `WasiCommandRunOptions`の不足から設計課題を見る

現在のfieldはpreopen host/guest、stdin bytes、stdout limitです。permission mode、複数preopen、stderr別limit、clock/random provider、network policyはありません。capabilitiesは外側の`CompileRunOptions`にあります。

fieldがない機能を「defaultで安全」と推測しません。permissionsが`all()`固定ならread-onlyは未実装であり、複数preopenがなければ一個だけ、network contextをbuildしていなければ実importがあってもhost link/ctxで動かない可能性があります。API surfaceは実装能力の上限を読む手掛かりになります。

## 13C　設計上の緊張関係

### 13C.1 fail-fastと複数診断

executionは副作用を伴うため、最初の確定違反で止めるfail-fastが適します。target mismatch後にtoolchainを起動して追加errorを集める必要はありません。一方CLI usabilityではcapability不足を複数まとめて返すWASIのようなcollectorが有用です。

境界は「同じ副作用段階で純粋に列挙できるか」で考えます。required capabilityの集合差は純粋なので全missingを返せます。target mismatch後のtool versionは別の副作用になるため進みません。

### 13C.2 共通化とengine固有性

`command_output`と`ExecutionOutcome`は共通化に成功していますが、Wasmの`run_stage`はtimeout semanticsが異なり、MIR/Wasmtime resource errorのtermination mappingも違います。無理に一つの関数へまとめるとengine固有の情報を失います。

共通化の候補はprocess supervision primitive、diagnostic builder、timing recorderであり、policy/termination mappingはadapter側に残す方がよいです。共通helperは「同じであるべき不変条件」を表すべきで、たまたま似たcodeを減らすだけではありません。

### 13C.3 reproducibilityとhost discovery

toolchain discoveryは環境/repository/PATHを使うため便利ですが、同じrequest JSONでもhostによって選ばれるbinaryが変わります。cache fingerprintは発見したartifact digestを含めることで誤hitを防ぎますが、完全なreproducible buildにはtoolchain manifest/lockでpathとdigestを固定する必要があります。

Wasm manifestはtool version/digestを多く残します。native AOTにも同等のartifact manifestを持たせれば、なぜ別のbytesになったかを比較しやすくなります。cache keyは内部再利用、manifestは外部provenanceとして役割を分けます。

### 13C.4 isolationと性能

in-process ORCはIPC/起動costを減らしますが、crash/environment/resource containmentが弱いです。executorは強い境界ですが、cold startとserialization costがあります。lazy materialization/sessionは性能を改善し得ますが、resident resourceの保持やlifetimeが長くなります。

正しい選択はbenchmark一個のp50だけで決まりません。trusted development REPL、CIでの未信頼code、production pluginなどthreat modelごとにdefaultを決めます。Remlの現optionsがisolation/materializationを別のenumにしているのは、この二軸を混同しないためです。

### 13C.5 flexibilityとstable diagnostic

external tool stderr heuristicは新tool versionに対して柔軟ですが、stable taxonomyが弱いです。dedicated executor schema/exit prefixはstableですが、parent/child version coordinationが必要です。Wasmparser/Wasmtimeのstructured error downcastは中間的で、message substring branchも残ります。

長期的には、Remlが所有するprocess間はversioned JSON/protobuf等のstructured envelopeを用い、外部toolにはraw outputとbest-effort classifierを併用するのが合理的です。classifierが外れてもraw stderrを失わない現設計はその土台になります。

## 13D　入口から出口までを追う八つのケーススタディ

ここでは一つのbranchだけでなく、利用者の意図が複数moduleを渡ってどう保たれるかを読みます。各ケースで「最初の入力」「途中に作られる表現」「所有者」「観測可能な出口」「変更時に壊れやすい契約」を確認します。

### 13D.1 case study 1: deterministic AOTをcache missから実行する

利用者がnative hostで、Deterministic profile、ambient environmentなし、cache directoryありの条件で、単純な`main`を実行するとします。CLIはproject contextからsource、manifest/lock digestを得て、target selectorをnativeへ解決します。`CompileRunOptions`にはcompiler version、optimization、empty capabilities、explicit environment map、timeout、cache directory、stdlib revision等が入ります。

`compile_and_run`はsourceをfileとして確認し、keep artifactsがないのでdebug制約には触れません。`cache_fingerprint`はsourceとdependency、project files、frontend/backend/native runtime/Rust runtimeをreadしてdigest化します。この段階でtool artifactが欠ければ`execution.cache.fingerprint_failed`となり、temporary compile workspaceすら作りません。cacheは任意の最適化ですが、有効にした以上はfingerprint failureを無視してuncached compileへfallbackしません。fallbackすれば「cache用に指定した依存identityを読めなかった」という再現性問題を隠すからです。

lookupがNoneならmissです。temporary `reml-run-*` directoryを作り、`build_plan`が四つのcommandを構築します。ここでlink commandの生成が失敗すれば`execution.aot.link_plan_failed`となります。まだfrontendを起動していないためtimingsは空です。link planは最後のstageに見えますが、commandの組み立て自体は全stage開始前に行います。platform/runtime pathの不整合を先に発見するためです。

`run_aot_lane`はcompatibility、engine、policy、stage orderを検査します。Deterministic profileでもcapabilitiesが空なので通ります。target nativeもhostに一致します。frontendはMIRを作り、backendはLLVM IR、llcはobject、linkerはprogramを作ります。各成功時にtimingとauditが増えます。

link完了後、programを明示environmentだけで起動します。programが0で終了すれば`Exited/Some(0)`、stdout/stderr、execute timingを持ちます。callerへ戻った`compile_and_run`はlink completed auditとexecutable fileを確認し、cacheへpublishします。publish成功auditを追加し、cache statusをMiss、keyをSomeにします。temporary workspaceは関数を抜けると削除されますが、cache entryへcopyされたexecutableはcomplete markerと共に残ります。

このケースの所有権は三層です。temporary directory ownerは`TempDir`、compile child ownerは`command_output`、cache publish ownerは`CacheLock`です。どれもscope/Dropでcleanupしますが、process crash時のdurabilityは同じではありません。TempDirはcrash cleanupを保証せず、cacheはmarkerでpartial entryを不可視にします。

outcomeを読むconsumerは、programが成功したこととcache publishが成功したことを分けます。publish failure diagnosticがあってもprogram terminationは変えません。CIがcache問題をwarningにするかfailureにするかは上位policyで決めます。

変更時に壊れやすいのは、compile optionのfingerprint漏れ、stage追加時のorder/code漏れ、link completed event名、executable pathです。cache publisherがaudit文字列に依存する点は、強い型を介さずに結合しています。将来`AotLaneResult`へlink completionをfieldとして持たせれば、JSON event spellingへの内部依存を減らせます。

### 13D.2 case study 2: 二回目のAOTがcache hitになる

同じsource、toolchain、optionで再実行するとfingerprint keyは同じになります。lookupはcomplete marker、manifest、executableを確認してpathを返します。compile workspaceと四stageは省略されますが、`run_cached_aot`はrequest compatibility、engine AOT、execution policyを再検査します。

なぜ一回目に検査済みのpolicyを再検査するのでしょうか。cache entryはcompile artifactの再利用権を示すだけで、今回のrun requestのprofile/capability/targetを許可しないからです。たとえば同じexecutableを後からConst profileでnative capability付きで実行しようとしても拒否すべきです。program args/environment/timeoutも今回のrequestから取ります。

cached executionはprocess groupとsignal forwardingを有効にしてprogramを起動します。timeoutなら`TimedOut`、signalなら`Signaled`、通常statusなら`Exited`です。audit started eventはengine/profile/cache hitと短縮keyを持ち、compile stage timingはありません。timingsにはexecuteだけがあります。これを「timing欠落」と誤判定せず、cache statusと組み合わせて読みます。

cache hit programが非zeroで終了してもentryを削除しません。artifactは正しく起動し、利用者programが入力に応じて非zeroを返しただけかもしれません。runtime panicやcrashを理由にcompile artifactをpoisonedとみなすpolicyは、再現性とdenial-of-serviceの観点から慎重に設計する必要があります。

source mtimeだけが変わりbytesが同じなら、path/digestをkey materialにする現実装ではdigestは同じでkeyも同じになります。project manifestのwhitespace変更はfile digestを変えるため、missになる可能性があります。semantic TOML canonicalizationではなくraw file contentをfingerprintする保守的設計です。hit率より「入力bytesが違えば別build」を選びます。

cache executableが外部改変されている場合、lookup時にmanifest digestを再照合するかが重要になります。現行cache manifestのfieldとlookup sourceを読んで判断しなければなりません。artifact integrityを強めるならpublish時のdigestを保存し、hitごとまたはtrusted storage policyに応じて検証します。大きなbinaryを毎回hashすることには性能上のtrade-offがあります。

### 13D.3 case study 3: debug AOT artifactを保持し、失敗を調べる

利用者がDebug profileと新規keep-artifacts pathを指定します。`compile_and_run`はこの組合せだけを許します。Normal profileで同じpathを指定すれば、source/toolchainを触る前に`execution.aot.keep_artifacts_denied`で拒否し、directoryも作りません。testはこの非副作用を確認します。

Debugでは指定pathを`create_dir`します。`create_dir_all`で既存directoryへ混ぜず、新規であることを要求します。frontendが失敗してもdirectoryは残り得ます。生成途中のstdout/stderrはoutcomeにあり、中間fileがあれば調査できます。成功outcomeではartifact directoryをpath stringとして返します。

debug artifactにMIR、LLVM IR、object、programが揃えば、stage境界を手動で再実行できます。MIRをV08 wire contract validatorへ、LLVM IRをbackend verifierへ、object/link symbolをplatform toolへ渡します。しかし保持artifactはcache正本ではありません。利用者が編集して再実行する場合、original outcome/cache keyとの対応は崩れます。

secretやabsolute source pathがMIR/debug metadata、LLVM IR、command logに含まれる可能性があるため、keep artifactsを公開添付する前にredaction reviewが必要です。Debug限定は安全保証ではなく、利用者に意図を確認する最初のgateです。

native build-onlyの`compile_native_artifact`は別のtransactionを使い、既存destinationをbackup/replaceします。run debug artifactのnew-directory policyと、build productのreplace policyを混同しません。前者は調査workspace、後者はcanonical deliverableです。

失敗stageを直したあと同じkeep pathで再実行すると、pathがすでに存在するためartifact directory invalidになります。古いartifactを自動上書きせず、別pathを使うか明示的に削除させます。これは比較材料を保つ一方、CLI ergonomicsではrun ID付きdirectory生成の改善余地があります。

### 13D.4 case study 4: MIR engineでbudget exhaustionを説明する

CLIがMIR engine、max steps 1000、max depth 128、allocation 1 MiB、wall timeout 100ms、trace enabledを選びます。`MirRunOptions`にはBTreeSetのcapabilities、source breakpoints、step mode、deterministic seedなども入ります。required featureをMIR engineとして検査し、Const profileならcapabilitiesが空でない場合に拒否します。

frontendがMIRを生成するまでの失敗はprocess timing/diagnosticです。load/prelink failureはinterpreter program作成前の拒否で、V09のschema/unsupported diagnosticをexecution outcomeへ写します。実行は64 MiB stack threadで行います。cancel flagはwall/resource controllerと共有され、host modeはprofileから決まります。

programが1000 stepを使い切ると、interpreter diagnostic codeが`execution.mir.budget_exhausted`となり、adapterはterminationを`TimedOut`へ写します。ここでOS processはkillされていません。logical machineがsafe pointでbudgetを検査し、structured resultとして戻ったということです。stdoutはbudgetを使い切るまでに生成した分、usageは消費steps/peak depth/allocation、traceは上限までのeventを持ちます。

同じ`TimedOut`でも、AOT child timeoutとはcleanup semanticsが異なります。MIRではdefer cleanup modeがordinary budget checkをskipする場合があり、V09で説明したresource releaseを試みます。AOTはSIGKILL相当のため、program-level deferが走らない可能性があります。上位consumerが「timeoutなら同じ状態」と考えてtransaction retryすると、副作用の差を見落とします。

trace eventsにsecret valueが含まれるかどうかやredactionの扱いは、V09のhost/trace policyに依存します。execution adapterはeventをそのままaudit JSONへ載せるため、max eventsはsizeを制限しても内容policyを代替しません。

budget数値を引き上げて成功したからといってprogram bugが直ったとは限りません。infinite recursion/loopの症状を先送りしただけかもしれません。usage trend、breakpoint snapshot、source mapを使ってアルゴリズムを調べます。

### 13D.5 case study 5: ORC executorでplugin bootstrapを許す

利用者はLLVM JIT、Executor isolation、Eager materialization、capabilities `jit`と`plugin`、ambient environmentなしを選びます。explicit allowed symbolsは空とします。`run_orc`はsourceとjit capabilityを確認し、executor self-checkを行います。feature有効を示すschemaが返らなければ、そこで終了します。

common policyはtarget host、profile、featureを確認します。`policy_symbols`はplugin capabilityを見てbootstrap symbolを1つ追加します。任意のnative/ffi symbolを許すわけではありません。backendが生成したIRのdeclare一覧は、contracts runtime symbol、LLVM intrinsic、plugin bootstrapだけに収まる必要があります。

executor argsには`--allow-symbol reml_std_system_runtime_bootstrap_plugin -- <module.ll> main ...`が入ります。environmentにはmacOSならsanitationを加え、inheritがfalseなので`env_clear`後に明示mapを渡します。executor mainは内部markerを消し、IRを読み、同じsymbol/ABI preflightをbridge call前にもう一度通します。parentとchildの二重検査はdefense in depthですが、allowlist sourceが同じlibraryなので独立実装ではありません。

bootstrap symbolの内部でどのpluginをloadするかはruntime/plugin contractの責務です。execution層が1つのsymbolを許したことは、任意のplugin artifactの署名、capability、ABI互換性を保証しません。後続のruntime/plugin分冊の検証へ接続します。

pluginがpanicすると、stderr signatureからprogram panic diagnosticが付く可能性があります。materialization時にsymbolが見つからなければinternal failureです。同じ「pluginが動かない」でも、lookup前かentry後かをterminationとstageで分けます。

executorがsignalで落ちた場合、parentはsignalをoutcomeへ写します。in-processならparent processごと落ち、outcomeを書けない可能性があります。未信頼pluginにはexecutor isolationが重要です。ただしexecutorが同じuser authorityを持つ限り、filesystem/network OS sandboxは別途必要です。

### 13D.6 case study 6: Core Wasm private reactorをbuildして監査する

利用者はtarget `wasm32-unknown-unknown`、build-only、keep artifacts pathを指定します。Core target contractのhost profileはNoneです。toolchain preflightでclang/llc 19、wasm-ld 19〜21を確認します。sourceとadapter/runtime sourceが存在してもtool versionが違えば拒否します。

frontendの後、MIRからpublic exportを選ぶmodeならvisibility/typeを検査します。private reactor buildならpublic exportは不要です。backendはWasm target LLVM IRを生成し、llcはwasm object、clangはportable runtime object、wasm-ldはentryなしのmoduleを作ります。

validatorはbinary featureを検査し、imports、exports、memory/table数を集めます。importがあれば、たとえhostが解決できそうでも拒否します。entryがなければ拒否し、余分なexportも拒否します。link successはartifact acceptanceではありません。

retained pathなのでmanifestを作ります。sourceからmoduleまでのdigestとtool version、surface、size、fuel/memory/timeoutを記録し、contract validatorを通してwriteします。build-onlyなのでWasmtime instanceは作らず、audit `execution.artifact_built`を追加して`Exited/Some(0)`を返します。

consumerはmanifestの`host_profile=None`を見て、「このbuild jobで実行検証済み」と誤解しません。`validation_passed=true`はbinary/surface contractのvalidationであり、entry call成功ではありません。execute laneのaudit/timingが別に必要です。

artifactをbrowserへ配布するなら、browser hostが`reml_core_entry_v1`とmemory/resource expectationを理解する必要があります。import-freeでも、JS glue、content type、CSP、integrityなどはexecution crateの現行manifestの対象外です。

### 13D.7 case study 7: library componentでaggregateを往復する

利用者はwasip2 reactor componentをbuild/runします。内部Core buildはunknown-unknown public export modeを使い、component adapter functionsをlinkします。MIR public function名と型を検査し、WIT名へ変換します。

Core module exportをcanonical prefixへrenameし、WIT library world metadataを埋めます。ComponentEncoder validation後にdecodeし、world expected exportsが存在することを確認します。Core manifestへcomponent/WIT digestとtool versionを加えます。

Wasmtime component engineでinstance化し、`run`、scalar、string、list、record、variant、option、resultをcallします。各値が同一のまま戻ることで、単にcomponent bytesがvalidなだけでなく、adapterのlift/lowerが期待通りであることを確認します。

このconformance invocationは、利用者programの全public functionを任意入力でtestするものではありません。固定名のecho surfaceがtoolchain adapterの代表型をカバーします。利用者固有functionのsemantic testには別suiteが必要です。

record field順やvariant case名がWITとReml typeでずれると、component validationまたはruntime Val比較が失敗します。型追加では、低水準Core signatureだけを合わせても不十分で、WIT semantic name/orderを正本にします。

run statusが非zeroであってもcomponent encoding/conformanceが成功していれば、それをprogram resultとして扱うべきかどうか、現実装のoutcome branchを確認します。adapter conformance failureとprogram nonzeroを1つの`component.failed`へ混ぜないtaxonomy改善も検討できます。

### 13D.8 case study 8: WASI commandを明示directoryで実行する

利用者はwasip2 command、required command capabilities、inherit environment false、明示env `MODE=test`、host temporary directoryのguest `/workspace`へのpreopen、stdin bytes、output limit、timeoutを指定します。

policyはtyped target、required capability集合、ambient env、preopen directoryを順に検査します。preopen pathがfileならcompile前に拒否します。build-onlyならhost pathは不要ですが、executeでは必須です。

内部Core stageはWASI adapter inputを作り、Preview 1 allowlistと`_start`/memoryを検証します。version固定adapterをComponentEncoderへ渡し、最終componentをdecodeします。actual importsをcapability manifestへ入れ、declared setと照合します。adapter updateで新interfaceが増えればここで発見します。

artifact manifestにはhost pathそのものではなくsurface/capabilities/resource、auditにはguest pathとenvironment keyを残します。secret env valueやhost directoryを必要以上に公開しません。

Wasmtime contextへmemory stdin、bounded stdout/stderr、args、explicit env、preopened dirを渡します。resource tableがopen handleを所有し、store dropでcleanupされます。fuel、memory limiter、epoch deadlineを設定し、typed WASI command bindingをinstantiateしてcallします。

guestが`/workspace/result.txt`へ書き込めば、host temporary directory内に現れます。現行permissionはallなのでwrite可能です。guestが`/etc/passwd`へaccessしようとしても、そのpathがpreopen namespace外ならWASI handleがありません。ただしsymlink等の具体semanticはWasmtime/WASI implementationとhost filesystemに依存するため、Reml unit二件だけで全escape resistanceを証明するわけではありません。

commandがinner Errを返せばstatus 1、trapならdiagnosticです。stdout/stderrはmemory pipeからlossy UTF-8へ変換します。binary outputのbyte完全性が必要ならOutcomeのString contractでは不足し、base64/bytes artifactを追加する必要があります。

timeout threadはcall終了時にcancelされ、joinされます。timeout trapはresource limit codeへ分類されますが、terminationは現在Rejectedになり得ます。consumerはcodeも読みます。実行後、temporary artifact directoryはdropされますが、preopen host directoryは利用者所有なので残ります。guest side effectとcompile artifact cleanupを区別します。

このケースが示すのは、WASIの安全性が一個のsandbox switchではなく、target/entry、adapter surface、capability reconciliation、environment、preopen、permission、resource limit、manifest/auditの積であることです。一層でも宣言と実装がずれれば、期待したleast authorityは成立しません。

## 13E　本巻の主張を証拠の強さで読む

### 13E.1 source inspectionで確定できること

固定commitのsourceを読めば、型のfield、branch順、定数、diagnostic code、command argument、feature/cfg、Drop実装、test fixtureの期待値は確定できます。たとえばAOT stage orderが四要素であること、Core fuelが10,000,000であること、WASI commandが20,000,000であること、ORC default stubがunavailable errorを返すことはsource上の事実です。

ただしsourceに書かれたcommandが現環境で起動できること、OS/filesystemが期待通り振る舞うこと、C++ linkが成功することはsource inspectionだけでは確定しません。`Command::new("llc")`があることはllcの存在証明ではなく、`#[cfg(feature="orc-jit")]`の実装があることはfeature有効artifactのbuild成功証明ではありません。

source commentも証拠の一部ですが、code behaviorと衝突すればcodeを正本にします。たとえば「timeout」とcommentがあっても、Wasm compile stageの`run_stage`が`Command::output()`だけならstage timeoutは実装されていません。説明はcommentの意図と現実装の差を明示します。

### 13E.2 unit test成功で確定できること

unit testをcurrent worktreeで実行して成功すれば、その入力、branch、assertionが現在のbuildで成立します。minimal Wasm bytesのvalidator受理、unknown ORC symbol拒否、cache complete marker、component aggregate round tripなどです。

test名は保証範囲そのものではありません。`resource_traps_have_stable_limit_diagnostic`が一つまたは数個のTrap variantをassertしても、全Wasmtime errorが正しく分類されるとは限りません。test bodyでfixtureとassertionを読みます。mock/fake shellを使うtestはorchestratorを保証し、real compiler/toolchainを保証しません。

filterされたtest、cfgでcompileされないtest、ignored testは成功件数には数えません。Cargo outputの「0 failed」だけでなく、各test binaryのrunning件数、filtered/ignored、featureを記録します。doc testが0件の場合も「doc behaviorを検証済み」とは言いません。

### 13E.3 integration test成功で強くなること

MIR DAP integrationは実binary processとframingを通すため、pure handler unitよりprocess protocolについて強い証拠になります。CLI shell integrationはargument parsing、dispatch、filesystem、fake tool/loopback serverを横断するため、module間の接続を確認できます。

それでもfixture境界を越えません。loopback registryの成功はremote TLS/DNS/auth serviceの成功ではなく、fake frontendの成功はreal frontend/backendのartifact compatibilityを示すものではありません。integrationというlabelだけでproduction end-to-endとは呼びません。

### 13E.4 実測traceが必要なこと

ORC feature有効時のC++ bridge、real LLVM 19.1+によるfrontend→IR→materialization、clang/llc/wasm-ldによるsource→Core/Component/WASI artifact、platform別signal/link、remote registryは環境を伴う実測が必要です。本巻では既存X0004のfeature無効拒否とX0010のpure minimal validator成功を利用しますが、feature有効時の成功へ外挿しません。

benchmarkも実測traceが必要です。benchmark sourceがp50/p95とRSSを出力することは確定できますが、どの値が得られるかやperformance regression thresholdは未確定です。測定時はCPU/OS/LLVM build、function count、sample数、cold/session/lazyの定義を保存します。

### 13E.5 推論として扱う設計評価

「complete markerはpartial publishを避ける」「executorはcrash containmentを改善する」「WIT digestはprovenanceを強める」といった説明は、source構造から合理的に導ける設計評価です。一方、「絶対にcorruptionしない」「完全なsandbox」「再現可能buildを保証する」のような強い主張には追加前提と試験が必要です。

本巻では、改善案も現行仕様と区別しています。text IR scannerをLLVM parserへ変える、outcome validatorを追加する、permissionをread-onlyにする、stage process timeoutを共通化する、といった記述は提案であり、current source behaviorではありません。読者が提案を既実装featureと誤認しないよう「必要になる」「改善余地」と表現します。

### 13E.6 negative evidenceの扱い

testに見当たらないことは、そのbehaviorが誤っている証明ではありません。しかし完全解説の保証主張には使えません。たとえばparallel signal forwarding testがなければ、global atomicのsourceから競合可能性を指摘できますが、実際にproductionでraceが発生したと断定しません。

逆に既知のfeature無効拒否やtool absenceは、engine設計全体の失敗ではありません。条件付きfeatureが正しくfail closedしたnegative traceです。成功だけを証拠とせず、期待した拒否がstable codeかつ副作用なしで起きることもcontract evidenceとして扱います。

### 13E.7 読者が自分で証拠を更新する方法

固定commitから先へ進むとき、最初にmanifest feature/dependency version、contracts schema/constants、public structs、diagnostic code、test cfgをdiffします。次にfocused unit、full default suite、必要なfeature job、real toolchain traceの順に広げます。本の古い数値や件数をcurrent truthとして流用しません。

behaviorが変わったら「文章を新codeへ合わせる」だけでなく、その変更が意図したcontract migrationかregressionかを仕様・test・decision recordで判断します。特にcache key、artifact manifest、health schema、WIT package、diagnostic codeは外部consumerを持ち得るため、silent changeを避けます。

この証拠階層を保つことが、「ソースコード完全解説」を単なるsource paraphraseにしない条件です。読者は何がコードに書かれ、何がテストされ、何が環境で再現され、何が設計推論または未確認かを区別した上で変更できます。

## 13F　execution変更をreviewするための実践的な観点

execution層のpatch reviewでは、変更された関数だけを眺めても安全性を判断しにくいです。requestからartifact、host、outcomeまでのどこで新しい意味が生じるかを確認します。以下ではreviewerが差分から問いを組み立てる方法を説明します。

最初に、変更が純粋な表示変更かcontract変更かを分類します。diagnostic messageの誤字修正は表示変更に見えますが、LLI/Wasmtime/parent processがmessage substringで分類している場合はbehaviorを変えます。stage名やaudit event名もinternal stringに見えても、cache publishやconsumerが参照します。文字列のreaderをrepository全体で検索してから互換性を判断します。

次に、副作用より前のgate順序を確認します。新しいtarget/capability checkがfrontend起動後へ置かれていないか、toolchain preflightがartifact directory作成後に不要なfileを残さないか、cache hitだけgateを迂回しないかを見ます。失敗testではdiagnostic codeだけでなく、marker fileやcounterを使って後続commandが起動しなかったことをassertします。

filesystem変更ではcanonical pathへ直接writeしていないかを見ます。temporary名が同じdirectoryにあるか、既存destinationのbackup、commit failure時のrollback、stale transaction conflict、successful cleanupを確認します。renameがatomicでも複数fileの一括commitやdurabilityは自動的に得られません。どの中間状態を次回処理が検出できるかを書き出します。

cache変更では、incorrect hitと余分なmissを区別します。key材料を欠く変更はincorrect hitを生みcorrectness defectになります。順序canonicalization不足や過剰なenvironment fieldは余分なmissを生み性能問題になります。両方を一つの「cache効率」で片付けず、mutation testで各fieldの期待を固定します。secretをkey材料へ入れる場合はserialize/log/storageの露出もreviewします。

process変更ではstdin/stdout/stderr、environment、current directory、process group、timeout、signal、wait/joinのlifecycleを確認します。stdoutだけを同期readするとstderr pipe deadlockを起こし得ます。kill後にwaitしなければzombieになり、readerをjoinしなければ出力が欠落し、guardの復元漏れがあれば次processへsignal handlerが残ります。Windows/no-Unix branchを忘れず、platform固有testがないなら保証を限定します。

FFI変更ではpointer lifetime、NUL、buffer capacity/termination、integer width、calling convention、ownership transfer、paired destroyを確認します。Rust側のsafe-looking wrapperはC++側preconditionを自動証明しません。C++ error pathでtracker/module/contextが解放されるか、Rust `Drop`がdouble destroyしないか、panic/unwindがFFI boundaryを越えないかを見ます。entry ABI text checkを変えたらactual function pointer typeと必ず照合します。

JIT symbol変更では、宣言を許すことと実addressを安全にcallできることを分けます。symbol spelling、signature、runtime ABI version、archive/dynamic library identity、capability、allowlist、auditを確認します。current process symbol generatorが解決する同名symbolはlink-timeの正準exportと同じとは限りません。duplicate definitionやplatform prefixのtestを追加します。

Wasm変更では、producer featureとvalidator feature、Core surfaceとComponent surface、build targetとhost profileを対応させます。backendがSIMDを出すのにvalidatorが拒否する、validatorがimportを許すのにhost linkerが提供しない、manifestが古いlimitを記録するといった三層のずれを探します。WAT unit、component round trip、real toolchain traceを役割別に用意します。

WIT/Component変更では、Reml名、Core export、canonical prefix、WIT名、decoded component exportを一行ずつ対応させます。型はCore signatureだけでなくfield/case name、string encoding、allocation/reallocation、ownership/dropを確認します。新しいaggregateのhappy pathだけでなくempty list、Unicode、最大/最小整数、unknown variant、error resultをtestします。

WASI変更では、宣言capability、actual import、host linker、WasiCtxへ与えるresourceが同じauthorityを表すかを見ます。manifestへread-onlyと書きながら`Perms::all()`を渡すような差は重大です。ambient environment、preopen host/guest、symlink、複数directory、stdout/stderr limit、clock/random provider、networkを個別に評価します。auditへsecretやhost private pathを出しません。

resource変更では、測っている量の定義を明記します。MIR allocationは累積概算、Wasm memoryはlinear memory、fuelはinstruction budget、epochはdeadline interrupt、process timeoutはwall clock pollです。同じ数値名`memory`や`timeout`でも範囲が違います。limit超過時のcleanupとtermination/diagnosticがengine間でどう違うかをtestします。

outcome変更ではfield相関を確認します。termination、exit status、signal、diagnostic、timing、audit、cache/artifactを同時にassertします。success fixtureだけでなくpolicy rejection、tool launch failure、stage nonzero、program nonzero、signal、timeout、publish failureを用意します。上位CLIがprocess exitへどう射影するかもintegrationで確認します。

最後に、reviewerは未検証の環境依存を明示します。default testがgreenでもfeature-gated ORC、real LLVM/Wasm toolchain、Windows/Linux/macOS、remote serviceが未実行なら、merge判断と文書の主張をその範囲へ限定します。必要なら別CI jobやtraceを受入条件にしますが、存在しない証拠を推測で補いません。

このreview方法の目的は変更を遅くすることではありません。責務を分解し、どの契約へどの証拠が必要かを早い段階で明らかにすることにあります。execution層では小さなoptionやstringの変更がcache、process、ABI、authority、consumerへ広がります。影響経路を先に描けば、局所patchを何度もやり直すより速く、しかも失敗時の説明可能性を保てます。

## 14　章末の理解確認

### 14.1 説明できるべき問い

1. なぜ`Exited`は成功と同義でないのか。
2. compatibility、feature、target、capability gateを副作用前に置く理由は何か。
3. stdout/stderrを2つのthreadで読むのはなぜか。
4. AOT stage orderを完全一致で検査するのはなぜか。
5. cache key correctnessがSHA-256だけでは決まらないのはなぜか。
6. complete markerがexecutable存在より強い公開条件になるのはなぜか。
7. LLI、in-process ORC、executor ORCの信頼境界はどう違うか。
8. symbol allowlistとentry ABI checkだけでsandboxと言えない理由は何か。
9. Core WasmとComponent、WASI commandのentry/import surfaceはどう違うか。
10. fuel、epoch、memory limitはそれぞれ何を制限し、何を制限しないか。
11. WIT/canonical ABIはpointer/length conventionの推測をどう減らすか。
12. declared capabilityとactual importを両方持つ理由は何か。

### 14.2 source-reading exercise

`run_aot_lane_mode`を開き、各early returnについて「起動済みstage」「timings」「audit」「artifact/cache」「termination」を表にしてください。次に、program timeoutとstage timeoutでfieldがどう違うか確認してください。

`CompileCache::publish_executable`と`lookup_executable`を読み、process crashが各writeの直後に起きた場合、次のlookupがvisibleと判定するかをstateごとに説明してください。lockがstaleになった場合の現在のbehaviorと改善案も書いてください。

`run_orc`を読み、同じIRがin-processとexecutorでどのargument/environment/return pathを通るか比較してください。feature無効buildでどこまで同じcodeが実行されるかも示してください。

`compile_core_wasm_impl`の3つのboolean wrapperを列挙し、それぞれtarget、entry、adapter、surface、executeの組合せを表にしてください。表に表せない無効な組合せが内部implで可能か検討してください。

`compile_wasi_command_component_impl`でcapabilityを検査する2箇所を見つけ、前段のrequired集合と後段のactual import reconciliationが検出する失敗の違いを説明してください。

### 14.3 小さな変更演習

cache fingerprintの`cpu_features`と`plugin_identities`をcanonical sortする設計案を書き、既存key migration、duplicate処理、semantic orderが必要な可能性を評価してください。実装前にtest caseを列挙します。

WASI `preopened_dir`をread-onlyにするpatchを設計し、contracts、CLI、options、manifest、audit、unit/integrationの変更一覧を作ってください。source codeを変更せず、まずauthorityが実装と宣言で一致する受入条件を書いてください。

ORC entry ABI checkをLLVM text scanからparser-based検査へ変える案を作り、quoted name、attribute、multiline signature、opaque pointer、calling conventionをどう扱うか示してください。

### 14.4 本巻の要約

execution crateは、多数のengineを一つに隠す層ではありません。差を明示したまま、共通request/outcome、preflight順序、process supervision、transaction、provenanceへ接続する層です。AOTは固定四stageとcache、MIRはresource/debug projection、LLI/ORCはJIT boundary、Core Wasmはsurface/resource artifact、ComponentはWIT/canonical ABI、WASIはcapabilityとhost resourceをそれぞれ所有します。

良い変更は、engine固有の意味を共通fieldへ無理に潰さず、同時にconsumerが判定できるstable termination/diagnosticを保ちます。良い失敗は、曖昧なfallbackで「動いたこと」にせず、policy、toolchain、surface、resourceのどこで契約が破れたかを副作用の少ない位置で返します。

次巻では、このexecution層が呼ぶLLVM backend内部へ入ります。共有MIRがLLVM type、basic block、control flow、call、runtime symbolへどうlowerされ、module verificationとpublish/link gateをどう通るかを読みます。本巻で見た`module.ll`、runtime symbol allowlist、object/link failureは、次巻の出口側から見た契約になります。

### Static Traits v1追補: package入力とcache

public `reml run`は`--trait-lock`、反復可能な`--trait-artifact`、`--trait-code-artifact`をMIR/AOT frontendへ転送します。JITはこのpackage code artifact経路を未対応としてfail-closeします。AOT cache fingerprintはlock/environment/code artifactを含み、同一入力の`miss → hit`とartifact変更後の`miss`をoutcomeで検証します。program結果が同じでも、impl setやcode hashが変わればstale executableを再利用しません。
