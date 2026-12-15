# WebAssembly のターゲット・成果物・権限

Reml から WebAssembly（Wasm）成果物を生成・実行するときの契約を定める。最初に[ターゲットと成果物の組み合わせ](#2-target-model)を選び、用途に応じて各成果物の ABI と権限を確認する。

| 目的 | 該当する契約 |
| --- | --- |
| ホストの I/O を使わない Core Wasm を生成する | [Core モジュール](#3-core-module-contract) |
| WIT で公開した関数をホストから呼び出す | [ライブラリ Component](#4-component-library-contract) |
| ホストから明示的に権限を受け取るコマンドを実行する | [WASI 0.2 コマンド](#5-wasi-02-command-contract) |
| Core Wasm をブラウザーで読み込む | [ブラウザー配布](#8-browser-deployment-profile) |

実行方式や結果の共通契約は[実行モード](../../execution/reference/execution-modes.md)、ビルドと実行の手順は[WebAssembly ガイド](../../../docs/guides/compiler/webassembly.md)を参照する。

<a name="1-status"></a>

## 対象と実装段階

本章の対象は、初期 WebAssembly 対応の正準 target 契約である。

「初期」は対応範囲を表し、未対応の機能は[初期対応の対象外](#10-non-goals)に示す。

**実装段階の記録:** 2026-08-04 時点の判定は Experimental である。

実装計画の終了記録は、完了した範囲、検証環境、既知の制限と Beta 昇格を別判定とする条件を記録している。

この過去の検証結果を、すべての環境・API が利用可能であることの保証にはしない。

<a name="2-target-model"></a>

## ターゲット・成果物・入口・ホスト

次の4つは別々の軸として扱う。target 名だけに成果物の形式や実行環境を詰め込まない。

| 軸 | 表すもの |
| --- | --- |
| canonical target | コンパイル先の正準名。初期 Wasm 対応では下表の2名を用いる |
| artifact | 生成する成果物の形式。Core module または Component |
| entry | 成果物の呼び出し方。reactor は関数を呼び出す形式、command は WASI command として起動する形式 |
| host | 成果物を実行する環境。`none` は実行 host を選んでいない状態を表す |

軸が別であっても、任意の組合せを許すわけではない。初期契約で認める組合せは次のとおりである。

| canonical target | artifact | entry | host | 用途 |
| --- | --- | --- | --- | --- |
| `wasm32-unknown-unknown` | Core module | reactor | none / Wasmtime / Browser | host I/O を使わないプログラムの移植性確認、コンパイラの初期動作確認、browser 配布 |
| `wasm32-wasip2` | Component | reactor | none / Wasmtime | WIT library |
| `wasm32-wasip2` | Component | command | none / Wasmtime | WASI 0.2 command |

`wasm32-unknown-unknown` は入口を省略すると `reactor` を選ぶ。`wasm32-wasip2` は `--entry command` または `--entry reactor` で用途を指定する。プロジェクトを実行・ビルドする場合は、`reml.toml` の `[execution]` に `target` と `entry` を設定することもできる。CLIの指定が同じ項目のプロジェクト設定に優先する。 `[build].entry` はRemlのソースファイルを指定する。

`wasm32-wasi`、`wasi-preview2`、`wasm32-unknown-wasip2` は、利用者向けの正準 target 名ではない。`wasm32-unknown-wasip2` は LLVM IR 内部の target triple としてのみ用いる。

Wasmtime と Browser は host であり、canonical target 名ではない。特に browser 配布でも target は `wasm32-unknown-unknown` のままである（[ブラウザー配布](#8-browser-deployment-profile)）。

### ビルドと実行の選択

- `reml build` は成果物を生成し、実行 host を選択しない。target 契約の `host_profile` は `none` とし、`--host` は受け付けない。
- `reml run` は実行 host と、その host に与える grant を選択する。現行 CLI の Wasm run では Wasmtime を既定とし、`--host wasmtime` でも明示できる。Browser への配布は[ブラウザー配布](#8-browser-deployment-profile)の契約に従う。

runner の option がコンパイラの target を暗黙に変更してはならない。

host の選択だけで host I/O が許可されるわけではなく、WASI command の権限は[WASI 0.2 コマンド](#5-wasi-02-command-contract)の条件に従う。

### 外部ツールチェーン

初期対応で用いる外部コード生成 toolchain の範囲は次のとおりである。

| tool | 対応する major version |
| --- | --- |
| Clang | 19 |
| LLVM `llc` | 19 |
| LLD `wasm-ld` | 19〜21（両端を含む） |

処理系は実際に取得した version 文字列を成果物 manifest へ保存する。

対応範囲外は frontend 起動前に `execution.wasm.toolchain_version_unsupported` で拒否する。必須 tool がない場合や version 情報を取得できない場合は `execution.wasm.toolchain_unavailable` とする。

診断コードの一覧は[診断](#9-diagnostics)を参照する。

<a name="10-non-goals"></a>

## 初期対応の対象外

初期対応では、次の範囲を扱わない。

- **target と ABI:** Preview 1 を正準 target にすること、native FFI を自動変換すること。
- **host の機能:** POSIX 全体、socket / network、threads、browser Web API の guest import。
- **Wasm・WASI の拡張:** Wasm GC、WASI 0.3 async。

Preview 1 を正準 target にしないことと、Component 生成内部で version を固定した Preview 1 adapter を使うことは区別する（[初期決定 D7](../../execution/decisions/wasm-targets.md#d7-wit-packageworldtoolchain採用)）。

WASI 0.3 の将来の意味論と昇格条件は[WASI 0.3 の非同期処理](../../../runtime/hosts/wasi/async-semantics.md)に定める。

<a name="3-core-module-contract"></a>

## Core モジュール

`wasm32-unknown-unknown` の Core module は host import を持たない。

必須 export は次の2件である。

| export | 役割 |
| --- | --- |
| `memory` | module の linear memory |
| `reml_core_entry_v1` | コンパイラ内部の reactor 呼び出し入口 |

この Core ABI はコンパイラ内部の契約であり、利用者向けの安定した公開 API にはしない。

Reml の `panic` を後始末の完了後に報告する Core module は、内部の `reml_wasm_panic_report_v1` も export できる。Wasmtime runner は終了値とこの報告を照合し、元の失敗と後始末の失敗を `execution.program.panic` に載せる。報告が長い場合は診断に省略を示す。 [後始末の契約](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)

`@requires_capability` を持つ Core module は、内部の `reml_wasm_prepare_launch_grants_v1` を export する。ホストは起動前に付与のバイト長を渡し、返された linear memory の位置へ `ID@STAGE` のコンマ区切りの列を書き込む。入口はモジュール初期化より前に付与を確定する。確定後の領域の要求は0を返す。関数は入口で確定した付与を照合し、同じIDの付与なしとStage不足を区別する。成果物 manifest は関数名・ID・必要なStageを `launch_capability_requirements` に記録する。 [実行時権限の診断](../../../spec/control/effects.md#42-capability-identity)

Component library の公開境界は[ライブラリ Component](#4-component-library-contract)で別に定める。

### Wasm 命令とモジュールの範囲

初期対応で有効にする Wasm 機能の範囲は次のとおりである。

この範囲は Wasm 命令・module の検証条件を示し、各 Reml 言語機能の対応完了を意味しない。

| 区分 | Wasm 機能 |
| --- | --- |
| 初期の基本範囲 | MVP、mutable globals（変更可能な global）、sign extension（符号拡張）、reference types（参照型）、bulk memory（メモリ等の一括操作） |
| 初期範囲外 | SIMD、threads、memory64 等。使用した場合は明示的な診断で拒否する |

**実装との照合:** 現行の Core 検証関数は `reml_core_entry_v1` の名前を必須とする一方、`memory` の存在や export の種別を同じ条件で確認していない。

上の必須要件は維持し、初期決定にある memory の条件付き記述との関係も含めて課題 F162で追跡する。

> **Core の検証記録。** 2026-10-31 に `core_control.reml` の生成が `__multi3` の未解決で停止した。2026-12-01 の公開 CLI による再検証では、同じ例が終了値 0 を返した。確認したツールチェーンと入力は記録を参照する。 過去の失敗 F167 再検証

<a name="4-component-library-contract"></a>

## ライブラリ Component

`wasm32-wasip2` の library Component（entry が reactor）の公開境界は、WIT による型・関数の定義と Canonical ABI である。

`@requires_capability` を含む Component は `library-with-launch-grants` world を公開する。ホストは初回呼び出しの前に `prepare-launch-grants` へ `ID@STAGE` のコンマ区切りの列を渡せる。成功するとインスタンスの付与が確定する。呼び出さずに `run` または直接公開関数を実行すると、空の付与を確定する。空の入力と確定後の設定要求には `false` を返す。

この world の直接公開関数は、既存の成功型を `ok`、実行失敗を `err(run-failure)` で返す。関数を経由して発生した実行時権限の拒否も、呼び出し元の後始末を実行してから返す。権限の拒否は `capability-denied` として、要求IDとStageを `ID@REQUIRED`、同じIDの付与が不足する場合は `ID@REQUIRED@ACTUAL` で伝える。公開CLIはそれぞれ `execution.capability.denied`、`execution.capability.stage_insufficient` に変換する。

Core 側の private aggregate layout（record・文字列・closure 等の内部表現）や `reml_component_*` という adapter 名を、Component の公開 WIT surface に露出してはならない。内部表現と公開境界の間は adapter が接続する。

### 呼出し結果と失敗

ライブラリの `run` は `result<s32, run-failure>` を返す。通常終了は戻り値を `ok` に入れる。終了値1も通常終了なら `ok(1)` になる。

Reml の `panic` が発生した場合は、後始末を実行してから `err` を返す。`run-failure` は主な失敗の発生元と内容、後始末の失敗の一覧を含む。各項目は `panic`、返却しようとした `Err`、権限の拒否を区別し、内容を文字列で伝える。後始末の失敗は発生順に並べ、文字列や一覧を省略した場合はその情報も返す。公開CLIは `panic` を報告する場合、終了値1と `execution.program.panic` を使用する。 [後始末の契約](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer) [WIT定義](../../../runtime/abi/wit/reml-program/program.wit)

### 公開する関数名と型

Reml の `pub` 関数だけを export 候補とする。公開する Reml 名は小文字の `snake_case`、対応する WIT 名は kebab-case とし、たとえば `read_file` を `read-file` へ写像する。

`pub` であることだけで、任意の名前・型の関数を公開できるわけではない。

初期の型写像は次の範囲とする。

| 境界での扱い | 型の種類 |
| --- | --- |
| 対応する写像 | scalar、string、list、tuple、record、variant、enum、flags、option、result |
| 拒否する型 | pointer、closure、effect、generic、resource。`target.wasm.unsupported_wit_type` で拒否する |

**実装範囲の注記:** 初期実装の終了記録にある Component adapter の対応は、初期の生成 shape に対するものであり、任意の WIT world から一般に adapter を自動生成する保証ではない。

共有の型写像、実際の Reml 成果物の生成、独立した ABI 適合試験を区別して確認する。

公開面の検査でWIT未対応型を見つけた場合は、`build` と `run` の両方で構造化診断の `code` に `target.wasm.unsupported_wit_type` を返し、`details` に引数または返値の位置と型を載せる。 公開CLIの検証

<a name="5-wasi-02-command-contract"></a>

## WASI 0.2 コマンド

`wasm32-wasip2` のcommand Componentは `wasi:cli/command@0.2.12` のworldに従い、`wasi:cli/run@0.2.12` を公開する。

`main` が整数を返す場合、WASIの `exit-with-code` に渡す終了値は整数の下位8 bitである。通常終了は、非ゼロの終了値も `exited` としてoutcomeに記録する。guestのtrapと資源上限での停止は `rejected` とし、それぞれの診断コードを記録する。 公開入口の終了値と診断の検証

command が後始末の完了後に Reml の `panic` を報告すると、Wasmtime runner は終了値1と `execution.program.panic` を同じ outcome に記録する。報告の転送には command の標準エラー出力を使う。runner は報告専用の中断を確認してから、その行を取り出して診断に変換する。 [後始末の契約](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)

### コマンドの権限

初期対応で用いる capability ID は次の8件である。

| capability ID | 対象 |
| --- | --- |
| `wasi.args` | command の引数 |
| `wasi.environment` | 明示して渡す環境変数 |
| `wasi.stdio` | 標準入力・標準出力・標準エラー出力 |
| `wasi.exit` | command の終了 |
| `wasi.clock.wall` | wall clock |
| `wasi.clock.monotonic` | monotonic clock |
| `wasi.random` | 乱数 |
| `wasi.filesystem.preopen` | 明示して事前に開く filesystem root |

### 最終 Component のインポートと実効権限

終了値と標準ストリームにはWASI 0.2のインターフェースを使う。Preview 1の関数を使うファイル変換などでは、必要な関数を固定版のreactor adapterで変換する。成果物のmanifestにはshimと、実際に使用した場合のPreview 1 adapterの版・SHA-256を記録する。

ビルド時に最終Componentのversion付きimportを調べ、必要なcapabilityを求める。リンクしたWasmオブジェクトやアーカイブとadapterが持ち込んだimportも含める。標準ストリームとファイルの両方が使う `wasi:io` インターフェースは、対応するホスト機能の権限に含める。WASI 0.2の対応表にないsocket、network、thread等のimportは公開前に拒否する。

`reml build` が出す `reml.wasi-capabilities/1` の `declared` と成果物manifestの `capabilities` は、最終Componentが要求するcapabilityを記録する。`reml run` はこの要求を実際に付与できる権限と照合する。不足する場合は `execution.wasi.grant_insufficient` に必要な権限と足りないオプションを記録し、コマンドの入口を呼び出す前に停止する。

実行時の `reml.wasi-capabilities/2` は要求、実効権限、実効権限のSHA-256を記録する。実効権限のschemaは `reml.wasi-effective-grant/1` とする。preopenのゲストパス、環境変数のキー、標準ストリームの方向、クロック・乱数の方針、資源上限を含める。実行時のcapability profile、成果物manifest、outcome v2は同じSHA-256を記録する。ホストのパスと環境変数の値はハッシュ入力の対象外とする。

WASI commandの関数属性は `launch_capability_requirements`、起動時にホストが渡したIDとStageは実効権限の `launch_capability_grants` に記録する。公開 `reml run` は実行要求の `--capability` から予約環境変数 `REML_LAUNCH_CAPABILITIES` を組み立て、同名の `--env` より優先する。

### 実行時の入力と公開するディレクトリ

終了、引数、環境変数のインターフェースは、必要な場合にホストが提供する。環境変数は `--env KEY=VALUE` で明示したものを渡す。標準ストリーム、クロック、乱数が必要な場合は `--capability` で許可する。たとえば `println` は `--capability wasi.stdio` で標準出力を使う。標準入力は `std.io.read_stdin(limit)` など、プログラムが呼び出した操作が読み取る。 `--wasi-stdin TEXT` は入力を使うコマンドに渡す。 [一括読取りと上限](../../../libraries/std/io/reference.md#54-bounded-whole-input-と表示)

公開するディレクトリの初期状態は空とする。ファイルシステムを要求するコマンドには `--wasi-preopen HOST::GUEST` で使える範囲を与える。ファイルパスの解決はその範囲内に閉じ、範囲外を指す `..` やsymlinkはホストが拒否する。終了値だけを返すコマンドは、preopenを指定せずに起動できる。

<a name="6-standard-api-availability"></a>

## 標準 API の利用可否

正準 `std.*` value API は全件、初期 Wasm 対応での役割に応じて次のいずれかへ分類する。

| 分類 | 意味と初期 Wasm での扱い |
| --- | --- |
| `pure` | host import を使わず、portable guest runtime だけで実装できる |
| `wasi_p2` | versioned WASI 0.2 interface と capability を必要とする |
| `native_only` | native ABI / OS service に依存し、Wasm では拒否する |
| `unsupported_initial` | 初期 milestone では扱わず、Wasm では拒否する |

この分類は、必要な実行基盤と拒否条件を表す。

`pure` や `wasi_p2` に分類されたことだけで、その API の生成経路・provider・対象環境での実行が実証済みになるわけではない。

特に `wasi_p2` は、必要な import / capability に加えて、現在利用できる guest bridge の範囲を確認する。

利用できない API は、link error、無言の no-op、native fallback にしてはならない。

処理系は `target.wasm.runtime_symbol_unavailable` 等の target 診断で、コンパイル時に拒否する。

Core moduleの `build` と `run` では、生成したオブジェクトが要求するポータブルランタイム関数と、実際に使うゲストランタイムの定義をリンク前に照合する。欠けている関数があれば、`target.wasm.runtime_symbol_unavailable` の `details.symbols` にそのシンボル名を記録する。標準Listでは `empty`、`singleton`、`is_empty`、`pop_front` をゲスト内で実行できる。 [Listの所有権契約](../../../libraries/std/collections/reference.md#52-runtime-所有権契約)

`std.io.println` は、entry が command の WASI Component で stdout へ接続する。

Core reactor では host I/O を追加せず拒否する。

API ごとの証拠は[標準ライブラリの最終 handoff](../../../libraries/std/maintenance.md)と対応する契約・fixture に従い、未監査の target / profile を対応済みへ読み替えない。

<a name="7-execution-limits-and-audit"></a>

## 実行上限と成果物の監査

### Wasmtime の実行上限

初期の Wasmtime command host（entry が command）の既定値は次のとおりである。

Core module、library Component、browser の各実行環境へ、この値を一律に適用するわけではない。

| 対象 | 既定上限 |
| --- | --- |
| fuel | 20,000,000 |
| linear memory | 64 MiB |
| stdout / stderr | それぞれ 1 MiB |
| wall timeout | 30秒 |

CLI で変更可能な項目も含め、実際に用いた fuel、memory、timeout、preopen guest path、環境変数の key allowlist、宣言 capability、actual imports を execution outcome の audit に記録する。

Wasmtimeで実行するCore module、library Component、commandでは、`--memory-limit` で指定した値を起動前に解決し、各線形メモリに適用する。指定、使用した分母と出所、バイト単位の上限は `execution.resource_limits` に記録する。 [指定形式と監査](../../execution/reference/execution-modes.md#22-実行時の資源制限)

commandのComponentとmanifestを検証した時点で、実効grantのdigestと上限を記録する。実行時にtrapや資源上限で停止した場合も、outcome v2で同じ値を参照できる。 実行結果と成果物の照合

実効 grant と digest の扱いは[WASI 0.2 コマンド](#5-wasi-02-command-contract)に従う。

fuel、stack、epoch deadlineによる停止、および線形メモリの初期容量が上限を超えた場合の起動拒否は `execution.wasm.resource_limit` に正規化する。

### 成果物マニフェストとサイズ予算

build 成果物には `manifest.json` を付け、schema を `reml.wasm-artifact/1` とする。

記録する内容は次のとおりである。

| 記録のまとまり | 内容 |
| --- | --- |
| 生成条件 | compiler version、型付き target 契約、artifact / entry kind、toolchain version |
| 生成段階の識別 | source、MIR、LLVM IR、object、runtime、adapter、最終 module の SHA-256 |
| 実際の公開面と権限 | actual imports / exports、capability。これらの列は辞書順・重複なしとする |
| 検証と上限 | validation 結果、artifact size、execution limit |

digest や target 契約が不正な manifest を publish してはならない。

値の形式が正しいことと、その値が同じ最終成果物を説明していることは別の確認である。

生成途中の Core 記録と最終 Component の記録を区別し、共有検証関数の field 間照合と生成段階の扱いは課題 F166で追跡する。

初期の成果物サイズ予算は Core module が 1 MiB、Component が 4 MiB である。

超過した場合は `execution.wasm.artifact_size_budget_exceeded` で拒否する。

ブラウザーローダーで取得できるバイト数は[ローダーの読取り上限](#ローダーのインポートと読取り上限)に従う。

<a name="8-browser-deployment-profile"></a>

## ブラウザー配布

ブラウザー配布には、ホストのインポートを持たない `wasm32-unknown-unknown` の Core モジュールを使う。ネイティブの検証用 API を提供する [`profile.web`](../../../runtime/profiles/web/reference.md) の利用条件は、同プロファイルの文書に従う。

package、loader、source map はそれぞれ次の schema を用いる。

| 対象 | schema |
| --- | --- |
| package | `reml.browser-package/1` |
| loader | `reml.browser-loader/1` |
| source map | `reml.browser-source-map/2` |

### ローダーのインポートと読取り上限

loader は Core module の actual imports が0件であることを再検証する。

DOM、fetch、timer、console その他の ambient Web API を guest へ渡してはならない。

loader 自体による module の取得は、guest が使う import とは区別する。

ホストは `instantiateRemlCore` の `launchCapabilityGrants` に、Capability ID ごとのStageを指定できる。Stageは `experimental`、`beta`、`stable` のいずれかとする。loader は明示された付与を Core の起動境界へ渡す。配布 manifest の `launch_capability_requirements` にはビルドで使用した要求が記録される。ホストが付与を省略した場合は、空の付与で起動する。

現行 loader の `maxModuleBytes` は既定で 16 MiB である。

URL から取得する場合は `Content-Length` ではなく、実際に読み取った本文の bytes を計数し、超過時に読み取りを停止する。

これは loader の読取上限であり、browser 全体のメモリ上限でも、前節の成果物サイズ予算の変更でもない。

### ローダーと実行時の診断

module の取得・検証・呼び出しを同じ失敗として扱わない。

| 条件 | 拒否・診断 |
| --- | --- |
| module の byte 数が上限を超える | `execution.wasm.resource_limit` |
| fetch / HTTP / 本文読取の失敗 | `execution.browser.artifact_unavailable` |
| 不正な Wasm のコンパイル | `WebAssembly.CompileError`。invoke 時の trap へ読み替えない |
| 要求した export がない、または関数ではない | `execution.browser.export_unavailable` |
| 起動時の付与を書き込めない | `execution.browser.launch_grants_unavailable` |
| 必要な付与がない、またはStage不足 | `execution.capability.denied` / `execution.capability.stage_insufficient` |
| Reml の実行時報告に `panic` がある | `execution.program.panic` |
| invoke 時の trap | `execution.wasm.trap` |

### ソースマップ

backend artifact が命令位置と source span の対応を公開しない場合、packager は1行1列を推測せず、`mapping_status: unknown` と `null` mapping を出力する。

trap に対応情報がある場合は source path / line / column を付ける。対応情報がない場合は診断の `source: null` / `source_mapping: unknown` を保ち、位置情報を捏造しない。

この扱いは後続の source mapping 判断に従う。

### 配信設定

MIME type は `application/wasm` とする。

CSP の `script-src` では `'wasm-unsafe-eval'` を許可し、`'unsafe-eval'` は要求しない。

Wasm に固有の許可と JavaScript の動的評価の許可の違いは [CSP Level 3](https://www.w3.org/TR/CSP3/)を、MIME type は [WebAssembly Web API](https://webassembly.github.io/spec/web-api/index.html)を参照する。

初期 profile は shared memory を使わないため、COOP / COEP を必須にしない。

shared memory の利用条件は別の範囲である（[SharedArrayBuffer の security requirements](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Global_Objects/SharedArrayBuffer#security_requirements)）。

loader の読取・後始末は堅牢化計画で検証されているが、同計画の固定 compiler 成果物による両browser E2Eは出自情報待ちである。

合成 module や一つの browser での確認を、その未完了条件の充足へ読み替えない。

<a name="9-diagnostics"></a>

## 診断

本節は、本章の規則に対応する主な診断コードを、確認する境界ごとに示す。

一般の実行診断と終了種別は[実行診断カタログ](../../execution/reference/execution-modes.md#8-実行診断カタログ)に従う。

診断コードだけで、すべての engine・host の実装や検証が完了したことを表すわけではない。

### ターゲットとツールチェーン

成果物の生成や実行に先立って、選択した契約と生成環境を確認する。

| code | 拒否する条件 |
| --- | --- |
| `execution.target.mismatch` | lane と canonical target が一致しない |
| `execution.target.combination_unsupported` | target / artifact / entry / host の組合せが未対応 |
| `execution.entry.required` | WASI Preview 2で `command` と `reactor` のどちらを使うか指定されていない |
| `execution.host.run_only` | `reml build` で実行ホストを指定した |
| `execution.wasm.toolchain_unavailable` | 必須 codegen tool、またはその version 情報を取得できない |
| `execution.wasm.toolchain_version_unsupported` | codegen tool の major version が対応範囲外 |

### コンパイルと成果物

利用する API・公開境界・保持する manifest・成果物サイズを確認する。

| code | 拒否する条件 |
| --- | --- |
| `target.wasm.runtime_symbol_unavailable` | 選択した target で標準 API / runtime symbol を利用できない |
| `target.wasm.native_ffi_unsupported` | native C ABI、または未分類の外部 symbol を Wasm target で使う |
| `target.wasm.unsupported_wit_type` | WIT の公開境界へ出せない型を使う |
| `execution.wasm.artifact_manifest_failed` | 成果物 manifest の生成または検証に失敗 |
| `execution.wasm.artifact_size_budget_exceeded` | 初期の成果物サイズ予算を超過 |

WIT未対応型の報告形式は[ライブラリ Component](#4-component-library-contract)、manifestと最終成果物の照合は[実行上限と成果物の監査](#7-execution-limits-and-audit)を参照する。

### WASI コマンドの権限とホスト入力

capability の宣言、実際の import、実効 grant、明示した環境と preopen を[WASI 0.2 コマンド](#5-wasi-02-command-contract)に従って確認する。

| code | 拒否する条件 |
| --- | --- |
| `execution.wasi.grant_insufficient` | 最終Componentが要求するcapabilityを実行設定が満たさない |
| `execution.wasi.dependency_invalid` | リンク依存のWasmオブジェクトまたはアーカイブを読み込めない |
| `execution.wasi.capability_mismatch` | actual imports と capability manifest が不一致 |
| `execution.wasi.ambient_environment_denied` | ambient な全環境の継承を要求 |
| `execution.wasi.preopen_invalid` | 明示した preopen root が不正 |

### 実行とブラウザーローダー

資源上限による停止、guest の trap、loader による取得・呼び出しの失敗を区別する。

| code | 条件と適用先 |
| --- | --- |
| `execution.wasm.resource_limit` | Wasmtime の fuel / stack / timeout / memory 制限、または browser loader の module byte 上限 |
| `execution.program.panic` | Wasmtime またはブラウザーローダーが Reml の `panic` と識別した場合 |
| `execution.wasm.trap` | Wasm の trap。browser の invoke では[ブラウザー配布](#8-browser-deployment-profile)の source mapping を付ける |
| `execution.browser.ambient_import_denied` | browser profile の Core module に host import がある |
| `execution.browser.artifact_unavailable` | loader の fetch / HTTP / 本文読取が失敗 |
| `execution.browser.export_unavailable` | ローダーが要求したエクスポートがない、または関数ではない |
| `execution.browser.launch_grants_unavailable` | ローダーが起動時の付与を書き込めない |

不正な Wasm のコンパイルによる `WebAssembly.CompileError` は、browser の invoke 時の trap と区別する。

Wasmtime でのプログラムの panic と一般の trap の分類も、browser loader の分類と一律に同じものとはしない。

`panic` と後始末は[失敗と後始末](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)、ブラウザーでの診断は[ローダーと実行時の診断](#ローダーと実行時の診断)を参照する。
