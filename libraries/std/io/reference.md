# `std.io`

> 正準名: `std.io`
>
> 目的: `std.io` として、移植的 I/O・stream・buffer・watcher・print の基本契約を定義する。

本章は、読み書きのstream、buffer、file操作、watcher、表示の入口をまとめる。I/O操作そのものの契約と、パスの検証、診断の表示、非同期処理を担当する他モジュールとの境界を確認してから、個別APIへ進む。

最初に[§1の責務分担](#1-位置付け)と[§2の読み方](#2-本章の読み方)を読み、[§3の成熟度と計画APIの区分](#3-api-成熟度と責務境界)、[§4.1の正準名と互換入口](#41-正準namespaceと互換入口)を確認する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 効果タグ | `effect {io}`, `effect {write}`, `effect {mem}`, `effect {io.blocking}`, `effect {io.async}`, `effect {security}` |
| 正準名 | `std.io` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.concurrency`, `std.path`, `std.time`, `std.text` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.path`](../path/reference.md), [`std.errors`](../errors/reference.md), [`std.system`](../system/reference.md), [`std.concurrency`](../concurrency/reference.md) |

正式仕様という区分は、本章の契約の位置付けを示す。個別APIの実装時点、計画中の高位API、engine・targetごとの提供範囲は、[§3](#3-api-成熟度と責務境界)と各APIの本文で確認する。章全体のステータスだけから、すべての入口が同じ環境で使えるとは判断しない。

効果タグは、本章で扱う操作の分類であり、各呼出しに6タグすべてを要求する一覧ではない。必要な効果は個別の署名と条件に従う。契約参照モジュールは規則を読み合わせる先であり、利用者のimportや実装のlink依存とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章が直接定めるI/O契約と、関連する正本へ委ねる責務を分けて読む。

- 本章は `std.io` の正本章である。
- `std.io` は stream、buffer、channel、watcher、print の入口であり、移植的な I/O 契約の正本を担う。
- パス抽象と検証は `std.path` へ分ける。
- CSV、JSON、バイナリの形式と値の変換は `std.encode` へ分ける。`Reader` と `Writer` を直接使う操作は、[§5.5](#55-csvjsonバイナリの読み書き)で扱う。
- 診断の基本モデルは `std.errors.diagnostic`、report / transport は診断の出力、監査相関は監査の記録を参照する。
- watcher や非同期橋渡しは `std.concurrency.*` を参照しつつ整理し、本章は同期 API と移植的 I/O 契約の正準面を優先する。
- file / attrs のような filesystem 固有契約は、将来の `std.fs` 側へ分離し得るが、現時点では本章で扱う。

| 調べたいこと | 担当する正本 | 確認する範囲 |
| --- | --- | --- |
| 同期I/O、stream、file、buffer、watcher、print | 本章の[§4](#4-基本公開面)・[§5](#5-ファイルストリーム契約)・[§6](#6-バッファtext-streamwatcher) | 公開入口と読み書き・保持・失敗の個別契約 |
| パスの抽象と検証 | [`std.path`](../path/reference.md) | I/O操作へ渡すパスの意味と安全条件 |
| 診断の内容モデル | [std.errors §8 `std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) | I/Oの失敗を共通診断へ接続する基本モデル |
| 診断のreport・表示・transport | [診断の出力](../../../runtime/reference/diagnostics-audit-capabilities.md) | 診断内容を利用者やツールへ提示する処理 |
| 監査の相関 | [監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md#6-stdsystemaudit-auditenvelope) | audit IDやevent・metadataを関連付ける規約 |
| channel、backpressure、watcherの非同期橋渡し | [`std.concurrency`](../concurrency/reference.md) | 同期I/Oから非同期transport・flow制御への境界 |

filesystem操作の現在の正準配置は、[§4.1の`std.io.fs`](#41-正準namespaceと互換入口)を参照する。上に述べた将来の`std.fs`への分離案と、この現在のnamespaceを区別し、分離済みだと読み替えない。

I/Oの成熟度を記した時点とAPIごとの提供範囲、公開名・効果・所有・失敗と各consumerの対応は実行台帳F06で照合する。Rust内部のmoduleや再公開の存在は、同じ綴りのReml公開入口や全engineの実行証拠とは分けて確認する。

## 2. 本章の読み方

利用する操作を探し、その公開名・型・失敗・所有の条件から関連する正本へ進む。まず以下の4項で本章の範囲を確認する。

- `std.io` の契約は本章にまとめる。
- `Reader` / `Writer` / buffered / watcher / print など、日常利用で直接触る移植的 I/O 語彙を本章から案内する。
- `IoError` の意味論は本章に残すが、diagnostics への射影は `std.errors.diagnostic` / 診断の出力を参照する。
- 非同期 I/O の transport や pool 運用は `std.concurrency.*` の正本を参照し、本章では同期 I/O からの境界だけを定義する。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 正準namespaceと移行中の互換名 | [§4.1](#41-正準namespaceと互換入口) |
| Reader / Writer、共通エラーと下位領域 | [§4.2](#42-sibling-章への読み分け) |
| fileの操作、pathやwhole-inputの条件 | [§5](#5-ファイルストリーム契約) |
| buffer、text codec、watcherと個別の物理ABI | [§6](#6-バッファtext-streamwatcher) |
| 解放・監査と非同期I/Oの境界 | [§7](#7-リソース解放監査非同期統合) |
| ガイドと実例 | [§8](#8-ガイドと実例) |
| 旧章からの移行と関連する正本 | [§9 互換注記](#9-互換注記) |
| スコープ付きファイル操作の失効・解放・教材 | [公開 MIR のスコープ付きファイル I/O](#公開-mir-のスコープ付きファイル-io) |
| 行出力とCLIのヘルプ・エラー整形 | [第10節「std.io.print: ヘルプとエラー整形」](#10-stdioprint-ヘルプとエラー整形) |

高位effect handlerのモデルは[§3.1〜§3.3](#31-効果ハンドラ正準-api計画-api)で扱う。通常のdirect-call入口を使う契約と、`perform Io.*`へ正規化する計画を分けて読む。

## 3. API 成熟度と責務境界

`std.io` 章は公開契約を次の 3 区分で管理する。

下表はAPI群を探すための分類である。具体的な署名と失敗・所有は個別節、実装の証拠とengine・targetの範囲はその対応記録に従う。「実装済み」という分類を、すべての公開綴り・利用環境で同じ実行経路があることの保証にはしない。

| 区分 | 主な API 群 | 状態 |
| --- | --- | --- |
| 正式 API（実装済み） | `Reader` / `Writer`, `copy`, `with_reader`, `with_writer`, `File::open/create/metadata/remove/sync_all/sync_data`, `buffered/read_line`, `decode_stream/encode_stream`, `watch/watch_with_limits/close_watcher`, `with_file/with_temp_dir` | runtime 実装と整合 |
| 計画 API | `IoOpenMode` / `IoHandle` を用いる効果ハンドラ正準 API、`batch_process_files` / `stream_file_contents` / `IoPool`、`track_resources` 系デバッグ API | 後続フェーズで導入 |

**2026-04-21の実装記録。** 次の注記は、記載日のfixed pipelineと計画APIの境界を残したものである。

> **current contract と計画 API の境界**:
> 2026-04-21 時点の current fixed pipeline owner は `Reader` / `Writer` / `copy` / `with_reader` / `with_writer` / `decode_stream` / `encode_stream` / `watch` 系の direct-call path です。本章にある `perform Io.*` は高位 virtualization の正準形を示す **計画 API** であり、現時点で source-level current truth として一律に実装済みとはみなしません。

引用中の「現時点」は2026-04-21を指す。現在の個別direct-call契約は後続のAPI・物理ABIの節で確認し、高位handlerの型・対応モデルは§3.1〜§3.3を計画として読む。移行中の実装名、公開名、利用環境、証拠の時点の照合は実行台帳F06で追跡する。

**関連モジュールの責務。** 診断の内容、監査相関、非同期の運用は、それぞれの正本へ接続する。

| モジュール | 正準責務 | 代表 API | 参照先 |
| --- | --- | --- | --- |
| `std.io` | 同期 I/O 実体、`Reader` / `Writer`、watcher、text stream 連携 | `copy`, `with_reader`, `sync_all`, `watch_with_limits`, `decode_stream` | `libraries/std/io/src/*` |
| `std.path` | パス抽象、正規化、結合、検証、glob | `path`, `join`, `normalize`, `glob`, `normalize_path_str` | [`std.path`](../path/reference.md) |
| `std.errors.diagnostic` / 診断の出力 | `Diagnostic` 基本モデル、`metadata.io.*` / `unicode.*` キーの診断射影 | `IoError::into_diagnostic`, render / sink | [`std.errors`](../errors/reference.md), [`std.system`](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| `std.concurrency.*` | watcher transport、async bridge、timeout / pool 運用 | async read / write bridge, channel, stream | [`std.concurrency`](../concurrency/reference.md) |

### 3.1 効果ハンドラ正準 API（計画 API）

本節は `Io` 効果の宣言と、既定の提供元を接続する計画を示す。`--experimental-effects` を有効にしたコンパイルでは、標準の宣言を使って `perform Io.open(...)` と `handler Io` を型検査する。ソースに同名の効果を宣言した場合、その宣言が優先される。以下はコンパイラーが登録する標準宣言である。 [Io効果の意味論](../../../spec/control/suspended-computation.md#e28-io-効果io-仮想化ドラフト)

`std.io` の高位 API を差し替え可能にするため、handler で捕捉可能な最小 operation 集合を次の通り定義する。

```reml
@effect_stage("beta")
@effect_realm("runtime.io")
effect Io : io {
  operation open : (Path, IoOpenMode) -> Result<IoHandle, IoError>
  operation read : (IoHandle, int) -> Result<bytes, IoError>
  operation write : (IoHandle, bytes) -> Result<int, IoError>
  operation flush : IoHandle -> Result<(), IoError>
  operation close : IoHandle -> Result<(), IoError>
}
```

- 既定の提供元はホストのファイル操作を行う前に、パスと操作に必要な Capability・Stage を検査する。
- `open` / `read` / `write` / `flush` / `close` を最小 operation とし、高位 API はこれらへ正規化される。
- 操作の入出力と型の役割は本章を正本とする。公開する型の表現は下のオープン指定を保持できることを条件とする。

操作節から同じ `Io` 操作を実行すると、外側のハンドラーを探す。対応する外側のハンドラーがなければ既定の提供元へ渡し、実I/Oに必要な権限とStageを検査する。継続を再開した計算は、捕捉された時点のハンドラーで次の操作を処理する。 [効果の再委譲](../../../spec/control/effects.md#effect_emission_and_latent_set)

補足:

実験機能を有効にしたMIRとmacOS arm64のLLVM AOTで、利用者のハンドラーによる捕捉と、未捕捉の標準 `Io` 操作を既定の提供元へ渡す経路を確認している。`reml test --engine mir --experimental-effects --effect-stage beta --capability runtime.io --io-fixture fixture.json example.reml` では、第3.4節のフィクスチャを `open`、`read`、`write`、`flush`、`close` から利用できる。macOS arm64では対応するネイティブランタイムを使い、同じ指定を `--engine aot` でも実行できる。

実ファイル操作では、読み取り時は `io.fs.read`、書き込み時は `io.fs.write` を安定Stageで検査する。`open` は親ディレクトリ指定を含むパスを拒否する。`close` は終了処理の成否にかかわらず対象の `IoHandle` を失効させる。ネイティブAOTの `deterministic` プロファイルで `Io.open` を使う場合は、フィクスチャを明示する。

表示や入力検証に使うパスの事前検査は `std.path.resolve_under_lexically(root, child)` で行う。ルートを制約して実ファイルを開く場合は、[§5.3.1](#531-ルートを制約した読み取り)の `DirectoryRoot` を使う。 [字句検査と実体の検査](../path/reference.md#3-セキュリティヘルパ) [ルートを制約したI/Oの設計](decisions/rationale.md#n81-パスの事前検査とルートを制約したio)

CLIの実行結果を `--outcome` で保存すると、MIRとネイティブAOTは標準 `Io` の既定提供元の監査を `audit` に記録する。同期の実ファイル操作は、許可時に `io.effect.operation` の `blocking` が `true` となり、拒否時は `false` となる。ネイティブAOTが1 MiBの監査保存上限に達した場合は、完全な記録に続けて `execution.standard_io_audit_truncated` を一度記録する。

### 3.2 基本型

```reml
pub enum IoOpenMode =
  | Read
  | Write
  | Append
  | Create
  | Truncate
  | CreateWith(FileOptions)

pub type IoHandle = opaque
```

| 型 | モデル内の役割 | 読み合わせる契約 |
| --- | --- | --- |
| `IoOpenMode` | オープン指定を提供元へ伝える。上の5種類は代表例 | 下の変換規則と§3.3の`create`の対応 |
| `IoHandle` | runtimeが管理するopaqueな資源の識別 | fd / handleを直接公開しない規則と`close`の対応 |

- `IoOpenMode.CreateWith(options)` は `FileOptions` を提供元へ渡す。追記を有効にしてファイルを作る場合も、追記指定と作成操作の意味を保持する。提供元は [FileOptionsの検証規則](#5-ファイルストリーム契約) に従う。
- `IoHandle` は runtime 内部で `File` / `Reader` / `Writer` 識別子に対応する opaque 値であり、fd / handle を利用者へ直接露出しない。

ここでの型の役割と、Reml公開型としての登録、値を生成・保持・解放する入口、Rust内部の表現を区別する。内部のraw IDやstructの存在だけから、同じ形の公開constructorやrecordの構築方法を補わない。

### 3.3 既存 API との対応

既存APIが担う処理を、計画中のoperationへどう対応付けるかを読む表である。operation列を、現在のdirect-callを機械的に置換する利用手順としては扱わない。

| 既存 API | 正準 operation への展開 | capability / stage 要件 | 互換方針 |
| --- | --- | --- | --- |
| `open(path)` | `perform Io.open(path, Read)` | `io.fs.read`, `StageRequirement::AtLeast(Stable)` | default profile では既存挙動を維持 |
| `create(path, options)` | `perform Io.open(path, mode_from(options))` | `io.fs.write`, `StageRequirement::AtLeast(Stable)` | `FileOptions` を `IoOpenMode` へ変換 |
| `Reader.read` / `read_exact` | `perform Io.read(handle, size)` | `io.fs.read`, `StageRequirement::AtLeast(Stable)` | バッファ処理は従来実装を再利用 |
| `Writer.write` | `perform Io.write(handle, bytes)` | `io.fs.write`, `StageRequirement::AtLeast(Stable)` | 実際に書いたバイト数を返す |
| `Writer.flush` | `perform Io.flush(handle)` | `io.fs.write`, `StageRequirement::AtLeast(Stable)` | 書き込み結果とは独立して成功・失敗を返す |
| `with_reader` / `with_writer` | `perform Io.close(handle)` を `defer` で保証 | `io.fs.read` / `io.fs.write`, `StageRequirement::AtLeast(Stable)` | 既存の解放保証を維持 |
| `copy(reader, writer)` | `Io.read` + `Io.write` のループ | `io.fs.read`, `io.fs.write`, `StageRequirement::AtLeast(Stable)` | `metadata.io.helper = "copy"` を継承 |

標準 `Io` のハンドラーが有効なスコープでは、`std.io.open` と `std.io.stream.open_reader` は `Io.open(path, Read)`、`std.io.create` と `std.io.stream.open_writer` は `Io.open(path, CreateWith(options))` として捕捉できる。呼び出し先の関数がこれらのAPIを使ったときも、呼び出し元のハンドラーが受け取る。ハンドラーが成功した `IoHandle` で再開した場合、呼び出し元は `File` として受け取る。

`reml test --io-fixture` を指定すると、同じオープンAPIをフィクスチャのメモリ提供元で実行できる。利用者の標準 `Io` ハンドラーが操作を捕捉した場合は、そのハンドラーを使う。これらのオープン API にフィクスチャや標準ハンドラーを指定しない場合、AOT は通常の直接呼び出しを使い、MIR では標準 `Io` ハンドラーが必要となる。MIR でスコープ付き API が実ファイルを直接扱う条件は[公開 MIR のスコープ付きファイル I/O](#公開-mir-のスコープ付きファイル-io)を参照する。

こうして受け取った `File` の `read_exact`、`write`、`flush` と `std.io.stream.close` は、それぞれ標準 `Io` の `read`、`write`、`flush`、`close` に渡す。捕捉されない操作はハンドルを発行した提供元が実行する。`read_exact(0)` は空のバイト列を返す。正の長さを指定した `read_exact` は要求した長さまで短い読み取りを繰り返し、途中で空の読み取り結果を受け取ると `UnexpectedEof` を返す。`write` は提供元が報告した実際のバイト数を返す。`flush` の失敗後も明示的に `close` を呼べる。

標準 `Io` の既定提供元が発行したハンドルは、取得した `File` を含む最後の所有参照がなくなった時点で、発行元が解放を試みる。明示 `close` と暗黙解放は同じ資源を失効させるため、解放の試行は一回になる。暗黙解放は本体の返却値を維持する。解放の成否を呼び出し側で扱う場合は `std.io.stream.close` の結果を使う。通常終了、`try` による早期返却、`File` を保持する継続の放棄はMIRとmacOS arm64 LLVM AOTで確認した。到達済みの `defer` は、所有権を保持している `File` を後始末の間も利用できる。独立した値の暗黙解放の前後関係は [D.3](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer) の規則に従う。

標準ハンドラーが有効な `with_reader` と `with_writer` では、それぞれ `Io.open(path, Read)` と `Io.open(path, Truncate)` で取得する。コールバックで借用する `Reader.read`、`Reader.read_exact`、`Writer.write`、`Writer.flush` は、取得したハンドルで対応する操作を呼ぶ。取得に成功した場合、コールバックの正常終了・失敗・継続の破棄のいずれでも借用を失効させ、`Io.close` を一度試みる。コールバックと解放の両方が失敗した場合はコールバックの失敗を主に保つ。コールバックのパニックと `Io.close` の `Err` が重なった場合、実行結果の `details.cleanup_failures` に `io.close_failed` を記録する。

可変バッファ版の `read` は `Io.read` が返したバイトを `Buffer<u8>` の先頭に反映し、長さと未使用の末尾を保つ。空バッファでは提供元を呼ばず、EOFでは内容を保って `Ok(0)` を返す。標準 `Io` から取得した資源を使う `copy` は、読み取ったバイト列の部分書き込みを残りの位置から繰り返す。書き込みがゼロ件なら `WriteZero` を返し、EOFまで転送できたら `flush` の結果を確認する。スコープ付き資源の解放は取得元の `with_reader` または `with_writer` が担う。

この表は **意味論上の正準化先** を示します。current implementation では、少なくとも次の読み分けを行います。

**direct-callと計画の提供範囲。**

* 標準ハンドラーのない `with_reader` / `with_writer`、従来のReaderとWriterだけを使う `copy` は現在の直接呼び出しを使う。
* `perform Io.*` は高位 effect virtualization が安定化した後の source-level canonical path
* したがって、本表は「今日すぐ `perform Io.*` を書けば fixed pipeline で同等に動く」という保証ではなく、surface normalization の目標形を示す

**再開値とhandler側の結果。**

* `perform Io.*` を handler で捕捉する場合の `resume(v)` は、core effect contract と同じく、perform site を `v` で再開し、再開先の完了値を operation clause へ返す

`resume(v)`へ渡す値の型と、再開先が完了して`resume(v)`式へ返す値の型は別に確認する。正準のperform構文、探索・評価順、ワンショット再開と残余効果は[E.2.6](../../../spec/control/effects.md#effect_line_ordering)と[Io仮想化ドラフト](../../../spec/control/suspended-computation.md#e28-io-効果io-仮想化ドラフト)に従う。`Io`を捕捉したことだけで`security` / `audit` / `io.blocking`等の残余効果がなくなるとはしない。

**権限・Stageと照合事項。** 表の個別Capability IDとStage、ドラフトのrealm `runtime.io`、要求の宣言と実際のgrantは分けて確認する。Stage・Capability検証の正本は[std.system §22](../../../runtime/reference/diagnostics-audit-capabilities.md#22-stdsystemruntime-stage-と-capability-検証)を参照する。

`flush`の独立した失敗、mode変換が保持する情報、公開型・operation・providerとStageの対応は実行台帳F344で照合する。

### 3.4 テストのファイルI/Oフィクスチャ

`reml test --engine mir --io-fixture fixture.json example.reml` は、選択された各テストと再試行に独立したメモリファイルを用意する。macOS arm64では、対応するネイティブランタイムを使って `--engine aot` でも利用できる。ネイティブターゲットの第一級テストで使い、実行プロファイルは既定の `deterministic` とする。対応範囲外のエンジン、ターゲット、プロファイルとの組み合わせは `test.io.fixture_unsupported` で拒否する。

`files` は、I/O操作に渡すパス文字列から最初のバイト列への対応を指定する。各バイトは0以上255以下の整数とする。`operations` では `open`、`read`、`write`、`flush`、`close` ごとに `allow`、`fail`、`unsupported` を選べる。省略した操作は `allow` とする。次の例では `input.txt` を読み取り、`flush` の箇所だけで失敗を注入できる。

```json
{"files":{"input.txt":[97,98,99]},"operations":{"flush":"fail"}}
```

差し替えに対応するのは `with_reader`、`with_writer`、これらのハンドルに対する `Reader.read_exact`、`Writer.flush`、`stream.copy`、`decode_stream`、および `read_text` と `write_text`。ファイルがなければメモリ側で `NotFound` を返す。提供元で未対応にした操作は、対応する失敗型に操作名を含めて返す。例えば `decode_stream` で読み取りが未対応の場合は、`Diagnostic` のコードに `io.unsupported_platform` を入れる。エンジン自体が未対応の公開入口は、操作名を含む実行診断で拒否する。

JSONテストレポートの添付 `test.io.operations` には、提供元、パス、オープン指定、操作の順序と提供元の判定を記録する。AOTの添付はテストプロセスの実行で記録した操作を載せる。例えば、`stream.copy` の最後に行う `flush` に失敗を注入すると、スコープの `close` の試行を後続イベントとして確認できる。仮想ファイルの読み書きに実ファイル用の権限付与は不要で、ソースで宣言した権限や効果の検査は通常どおり行う。実ファイルを使うテストは `--profile normal --capability filesystem` で実行できる。

## 4. 基本公開面

本節の一覧は、I/Oの公開契約を機能ごとに探すための見取り図である。一覧中の短い名前だけでimport先を決めず、公開パスと互換名は[§4.1](#41-正準namespaceと互換入口)、型と個別操作の契約は[§4.2](#42-sibling-章への読み分け)以降で確認する。

- `Reader`, `Writer`
- `copy`, `with_reader`, `with_writer`
- `buffered`, `read_line`, `with_lines`
- `decode_stream`, `encode_stream`
- `watch`, `watch_with_limits`, `close_watcher`
- 下位章の見取り図: `std.io.stream`, `std.io.buffered`, `std.io.buffer`, `std.io.channel`, `std.io.print`, `std.io.watcher`

### 4.1 正準namespaceと互換入口

通常公開の正準入口はstream操作を`std.io.stream`、filesystem操作を`std.io.fs`へ配置する。

次は公開パス・型制約・引数・返値・効果を読むための署名一覧である。関数本体を持つ実行例ではない。`std.io.print`やwhole-input操作のように`std.io`直下で定める入口も、それぞれ記載したパスで読む。個別の利用条件は後続の契約を参照する。

```reml
pub fn std.io.stream.copy<R: Reader, W: Writer>(reader: &write R, writer: &write W) -> Result<uint, IoError> !{io, io.blocking}
pub fn std.io.stream.close<R: Close>(resource: R) -> Result<(), IoError> !{io}
pub fn std.io.fs.metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io.blocking}
pub fn std.io.fs.remove(path: Path) -> Result<(), IoError> !{io, io.blocking}
pub fn std.io.print(text: string) -> () !{io}
pub fn std.io.println(text: string) -> () !{io}
pub fn std.io.eprintln(text: string) -> () !{io}
pub fn std.io.eprintln_error(error: IoError) -> () !{io}
pub fn std.io.stdout() -> Writer !{io}
pub fn std.io.stderr() -> Writer !{io}
fn printf(template: string, args: ...) -> () !{io}
```

`std.io.copy`、`std.io.metadata`、`std.io.remove`のソース互換入口は、コンパイラ整理のC10で廃止した。移行するコードでは次の正準名を使う。

| 操作 | 現行の正準入口 | 廃止した旧名 |
| --- | --- | --- |
| ストリーム間のcopy | `std.io.stream.copy` | `std.io.copy` |
| filesystemのmetadata取得 | `std.io.fs.metadata` | `std.io.metadata` |
| filesystemのremove | `std.io.fs.remove` | `std.io.remove` |

- **copyの型制約と結果。** `std.io.stream.copy`は`R: Reader`と`W: Writer`を実際の型制約として要求し、成功時のbyte数を`uint`で返す。
- **metadataの所有権。** `std.io.fs.metadata`が返すsnapshotは入力Path storageから独立したowned nominal valueである。
- **removeの未対応target。** `std.io.fs.remove`にproviderがないtargetでは、規定のunsupported診断をfilesystem変更前に返す。
- **再exportの制限。** これら3関数をpreludeまたは浅い別namespaceへ再exportしない。

`copy` / `metadata`の物理ABIは[§5.1](#51-copy--metadata-の現行物理-abi)、whole-inputと表示の契約は[§5.4](#54-bounded-whole-input-と表示)へ進む。`stream.close`等の既決の署名と提供対象は[対応する設計判断](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-002-architecture-decision.md)も参照する。公開名の定義と、特定engine/targetでの提供・検証は分けて確認する。

[P30-022の判断](decisions/p30-022-ordinary-public-io-reopen-judgment.md)は旧名を受理していた時期の記録である。廃止後の正準名と型検査の対照はC69の記録を参照する。

### 4.2 sibling 章への読み分け

本節は、機能別の責務と、それを読むための基本宣言をまとめる。以下の`std.io.*`の分類は契約の読み分けであり、すべてが独立した仕様ファイルや公開namespaceとして提供済みであることを示さない。実際の公開パスと互換入口は[§4.1](#41-正準namespaceと互換入口)で確認する。

trait・関数・エラー型の宣言は、型、引数、返値、効果を読むための断片である。関数本体を持つ実行例とは区別し、個々の操作は次の詳細契約と読み合わせる。

| 確認する内容 | 宣言で読む対象 | 詳細契約 |
| --- | --- | --- |
| 読み書きの能力と操作 | `Reader` / `Writer`とstream関数 | [§6.7 trait method ABI](#67-動的readerwriterのtrait-method-abi)、[§6.8 stream操作](#68-移植的stream操作とpath一括write) |
| ストリームを開く入口とscope | `reader_open` / `writer_create`、`with_reader` / `with_writer` | [§5.2 最小入口](#52-reader_open--writer_create-の現行物理-abi)、[§6.5 scoped reader/writer](#65-scoped-readerwriterの現行物理abi) |
| 資源を閉じる能力 | `Close`と`std.io.stream.close` | [§5 Fileの契約](#5-ファイルストリーム契約)、[§7 解放と統合](#7-リソース解放監査非同期統合) |
| エラーと診断の情報 | `IoError` / `IoErrorKind`、診断への変換 | 本節末尾と[std.errors §3.1](../errors/reference.md#31-intodiagnostic-trait) |

- `Reader` / `Writer` / `copy` / `with_reader` / `with_writer` は `std.io.stream` の前半契約として読む。
- `buffered` / `read_line` は `std.io.buffered` の詳細契約へ送る。
- text rendering や CLI 向け表示整形は `std.io.print` を参照する。
- watcher の通知契約、close、limit 管理は `std.io.watcher` を参照する。
- channel 的な transport や backpressure は `std.io` 本体ではなく `std.concurrency.*` と接続して読む。

```reml
trait Reader {
  fn read(&write self, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, read, write, panic};
  fn read_exact(&write self, size: int) -> Result<bytes, IoError>;
}

trait Writer {
  fn write(&write self, buf: &bytes) -> Result<int, IoError>;
  fn flush(&write self) -> Result<(), IoError>;
}

trait Close {
  fn close(self) -> Result<(), IoError> !{io};
}

fn copy<R: Reader, W: Writer>(reader: &write R, writer: &write W) -> Result<uint, IoError> !{io, io.blocking}
fn with_reader<T>(path: Path, f: (Reader) -> Result<T, IoError>) -> Result<T, IoError> !{io, io.blocking}
fn with_writer<T>(path: Path, f: (Writer) -> Result<T, IoError>) -> Result<T, IoError> !{io, io.blocking}
fn reader_open(path: string) -> Result<Reader, IoError> !{io, io.blocking}
fn writer_create(path: string) -> Result<Writer, IoError> !{io, io.blocking}

fn std.io.stream.open_reader(path: Path) -> Result<File, IoError> !{io, io.blocking}
fn std.io.stream.open_writer(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io.blocking}
fn std.io.stream.read<R: Reader>(reader: &write R, max_bytes: uint) -> Result<bytes, IoError> !{io, read, write, panic}
fn std.io.stream.read_exact<R: Reader>(reader: &write R, size: uint) -> Result<bytes, IoError> !{io, write}
fn std.io.stream.write<W: Writer>(writer: &write W, bytes: &bytes) -> Result<uint, IoError> !{io, write}
fn std.io.stream.write_all<W: Writer>(writer: &write W, bytes: &bytes) -> Result<(), IoError> !{io, write}
fn std.io.stream.flush<W: Writer>(writer: &write W) -> Result<(), IoError> !{io, write}
fn std.io.write_bytes(path: Path, bytes: &bytes, options: FileOptions) -> Result<(), IoError> !{io, io.blocking}
```

```reml
pub type IoError = {
  kind: IoErrorKind,
  message: string,
  path: Option<Path>,
  operation: Option<string>,
  read_exact_eof: Option<{ partial: bytes, requested: int }>,
}

pub enum IoErrorKind = {
  NotFound,
  PermissionDenied,
  ConnectionRefused,
  InvalidInput,
  TimedOut,
  WriteZero,
  Interrupted,
  UnexpectedEof,
  OutOfMemory,
  LimitExceeded,
  SecurityViolation,
  UnsupportedPlatform,
  Closed,
  BrokenPipe,
  OutsideRoot,
  SymlinkForbidden,
  AlreadyExists,
  CrossDevice,
}
```

**公開エラーと内部文脈。** レコード宣言は、利用者が読み取る情報の形を示す。生成権限と内部情報の境界は次の規則で定める。

- `IoError` はI/O operationだけが生成できるnominal readonly recordである。利用者は5 fieldを読み取れるが、record literalから偽造できない。
- 標準のファイルストリームと一括テキスト操作では、`operation` に失敗を検出した段階を、`path` にその段階の対象ファイルを保持する。ファイルハンドルは取得時に指定されたパスを保持し、ハンドルの解放後も `IoError.path` を参照できる。パスを持たないストリームでは `path` は `None` になり得る。

| 失敗した段階 | `IoError.operation` | `IoError.path` |
| --- | --- | --- |
| 読み取り用に開く | `Some("OpenRead")` | 入力ファイル |
| 書き込み用に開く | `Some("OpenWrite")` | 出力ファイル |
| バイトを読み取る | `Some("Read")` | 入力ファイル |
| バイトを書き込む | `Some("Write")` | 出力ファイル |
| 書き込みをフラッシュする | `Some("Flush")` | 出力ファイル |
| ファイルを閉じる | `Some("Close")` | 閉じたファイル |

- `stream.copy` の読み取り失敗には Reader のパス、書き込みまたはフラッシュの失敗には Writer のパスが入る。複数資源を開く `with` でも `try` で返したエラーの操作名とパスを保つ。処理と後始末の両方が失敗した場合、処理のエラーの `kind`、`operation`、`path` を保持する。後始末だけが失敗した場合は `Close` とそのファイルのパスを返す。 [ファイル連結の実行例](../../../docs/examples/file_io/join_files/main.reml)
- `read_exact` が必要なバイト数に達する前に EOF になった場合の操作名は `ReadExact` とする。一括テキスト操作の引数、サイズ制限、復号に関するエラーは `ReadText` または `WriteText` で表す。
- `IoErrorKind.LimitExceeded` は明示されたbyte・buffer・queue上限の超過、`IoErrorKind.Closed` はclose済みresourceの再利用を表す。読み取り側が閉じたパイプへの書き込みは `IoErrorKind.BrokenPipe` を返す。
- `IoErrorKind.OutsideRoot` はルートを越える指定または解決に、`IoErrorKind.SymlinkForbidden` は指定されたポリシーで禁止されるリンクに対応する。
- `IoError.kind` の `==` は、公開コンストラクタに対するパターン一致と同じ種別を識別する。MIR と LLVM AOT で、`read_text` が返した `LimitExceeded`・`InvalidInput` を定数と照合した。 C70 の実行結果
- 標準の `read_exact(n)` が `n` バイトに達する前にEOFを検出した場合、`kind` は `UnexpectedEof`、`read_exact_eof` は `Some({ partial, requested })` になる。`requested` は元の要求数、`partial` は今回取得したバイト列で、入力位置は取得分だけ進む。取得前のEOFでは `partial` は空である。バイト列はエラー値が保有し、元のReaderを閉じた後も読み取れる。通常のI/O失敗や旧版の5フィールド表現では、この詳細は `None` になる。
- runtimeの`IoContext`と、timestamp、effects、buffer、watch、glob、platform、featureの内部情報は構造化診断の`extensions.io.*` / `metadata.io.*`へ必要な範囲で射影する。

**診断への変換とストリーム入口。**

```reml
pub fn std.io.format_error(error: IoError) -> string
```

- `format_error` は `操作名 パス: 原因` の形で人向けの一行を作る。`operation` が `None` なら `I/O` を使い、`path` が `None` ならパスとその直前の空白を省く。パスは `std.path.to_string` と同じ表記を使い、原因には `message` を使う。各項目の LF と CR はそれぞれ `\n` と `\r` に置き換える。
- `format_error` は `IoError` を借用して独立した `string` を返す純粋関数である。返値には末尾の改行を付けない。標準エラーへ一行で出力するには `std.io.eprintln_error` を使う。公開 MIR と LLVM AOT で提供する。 [ファイル連結の実行例](../../../docs/examples/file_io/join_files/main.reml)
- `IoError` は `IntoDiagnostic` を実装し、`metadata.io.*` と `extensions.io.*` の正準キーへ射影できなければならない。
- `reader_open` / `writer_create` は `with_reader` / `with_writer` を使わない最小ストリーム契約の入口として扱う。

**診断キーとruntimeの投影。**

- `metadata.io.helper` には `copy`, `with_reader`, `with_writer`, `decode_stream`, `encode_stream` などの補助 API 名を保存する。
- runtime 実装は `IoError::into_diagnostic` で `extensions["io"]` と `audit_metadata["io.error.kind"]` / `["io.path"]` / `["io.operation"]` などを併用してよい。
- これらの `io.*` / `io.error.*` キーは `std.io` の公開 canonical 名とは別の構造化診断キーであり、公開面とは切り分けて安定運用する。

公開`Diagnostic`への変換と、Rust内部の同名traitが返す`GuardDiagnostic`は分けて読む。変換traitと情報を保持する責務の正本は[std.errors §3.1](../errors/reference.md#31-intodiagnostic-trait)、公開診断の構造は[std.errors §8.1](../errors/reference.md#81-diagnostic-完全構造)を参照する。上のruntimeで許される投影方法だけから、公開型の構造や全consumerへの情報保存を判断しない。

trait/関数の型・効果と所有、`IoError`の生成権限・公開診断への接続は実行台帳F346で照合する。公開宣言、内部Rust型、特定engine/targetでの実行を区別し、未決の対応を新しい制約や提供保証へ置き換えない。

## 5. ファイル・ストリーム契約

本節は、Fileを生成する操作、生成された資源の所有と終了、設定値とmetadataの公開情報を定める。以下の短い操作名は署名を読むための表記であり、公開パスと互換入口は[§4.1](#41-正準namespaceと互換入口)に従う。宣言片と、操作の条件・提供範囲を記す本文を読み合わせる。

```reml
pub opaque type File

fn open(path: Path) -> Result<File, IoError> !{io, io.blocking}
fn create(path: Path, options: FileOptions) -> Result<File, IoError> !{io, io.blocking}
fn metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io.blocking}
fn remove(path: Path) -> Result<(), IoError> !{io, io.blocking}
fn sync_all(file: &write File) -> Result<(), IoError> !{io, io.blocking, write}
fn sync_data(file: &write File) -> Result<(), IoError> !{io, io.blocking, write}
```

**生成操作のproviderと借用。**

`open` / `create`のcurrent canonical providerはDarwin arm64 native AOTで監査済みのdirect-call ABIである。PathとFileOptionsはcall中だけ借用し、成功時だけunique `File` foreign-ownerを返す。MIR interpreter、JIT、Linux、Windows、Wasm、WASIへはこの証拠を外挿しない。

ローカルのファイル操作は、`Path`が保持する形式を実行環境と照合する。形式が異なる場合は、ファイルを開いたり変更したりする前に`IoErrorKind.InvalidInput`を返す。 [パスの形式と構築](../path/reference.md#2-基本公開面)

**Fileの生成権限と一意所有。**

`File` はOSファイル資源を一意に所有するnominal opaque handleである。`fd`、OS handle、open時のpath、Rust/Cの内部layoutは公開fieldではなく、record literal、整数、`Reader` / `Writer`から構築してはならない。生成権限は`open` / `create`の正準providerだけが持つ。暗黙copy/cloneは禁止し、値の移動後に元bindingを利用してはならない。

`File` と `TempDir` を関数に渡すと所有権が移り、受け取った関数を抜けるときに資源が閉じる。次のように使った後の束縛は、`ownership.unique.use_after_move` で拒否する。

- 普通の関数と総称関数（`fn f<R: Reader>(reader: R)`）の引数に渡す。自作のトレイトのメソッドを `self: Self` で呼ぶ場合も含む。
- `std.io.stream.close` などの、所有する引数に渡す。
- 別の名前に束縛する。組、レコード、リストなどに入れる。

借りるだけの操作は、続けて同じ束縛に使える。`read`、`read_exact`、`write`、`flush` のメソッド、`std.io.stream` の `read`、`read_exact`、`write`、`write_all`、`flush`、`copy`、`std.io.sync_all`、`std.io.sync_data`、`std.io.json`・`std.io.csv`・`std.io.binary` の読み書きがあたる。

関数に渡した後も同じファイルを使うときは、仮引数を `&write File` にする。呼び出しでは値をそのまま渡す。関数は呼び出しの間だけ資源を借り、抜けても閉じない。

```reml
use std.io as IO

fn skip<R: Reader>(reader: &write R, size: uint) -> Result<(), IoError> {
  let _ = try IO.stream.read_exact(reader, size)
  Ok(())
}

fn second_line(file: &write File) -> Result<bytes, IoError> {
  let _ = try skip(file, 16)
  file.read_exact(16)
}

fn lines(file: File) -> Result<bytes, IoError> {
  let _ = try second_line(file)
  file.read_exact(16)
}
```

- `&write R` は、型引数 `R` に `Reader` か `Writer` の制約があるときに使える。`File`、`std.io.reader_open` などで得た `Reader` と `Writer`、自作の型を渡せる。`std.io.with_reader` と `std.io.with_writer` の中で借りた資源も、直接渡せる。`&write Reader` のように型を書いてもよい。
- 渡す束縛は `let` でよい。借りた資源は、上に挙げた借りるだけの操作に使い、別の `&write` の仮引数へ貸し直せる。
- 借りた資源を返す、別の名前に束縛する、レコードなどに入れる、クロージャに捕捉すると、`ownership.storage.borrow_escape` で拒否する。`close` と、`fn f(file: File)` のような所有する仮引数にも渡せない。
- 同じ資源を、1回の呼び出しの2つの `&write` の仮引数へ渡すと、`ownership.storage.borrow_conflict` で拒否する。
- 読み取り専用の借用 `&File` では、読み書きできない。読み取りでもファイルの位置が進むためである。
- `|>` は左の値を先に束縛するので、`&write` の仮引数には使えない。

`File` を入れた組やレコードと、`File` を捕捉したクロージャは、中の `File` を共有する。これらは続けて使え、最後の1つがなくなったときに閉じる。

**明示closeとscope退出時の解放。**

`File`など明示close可能な標準resourceはconsuming `Close` traitを実装し、`std.io.stream.close(resource)`で一度だけ閉じる。最初のcloseは実資源を解放し、runtime ABIへ不正に同じtokenを再投入した場合は`IoErrorKind.Closed`としてfail-closedにする。通常のReml sourceではmove後のbinding再利用を型検査で拒否する。明示closeされないownerはlexical scope退出時のlast-dropでbest-effort releaseするが、drop fallbackを明示cleanup成功の証拠として扱わない。

**型とoperationの提供範囲・同期操作。**

型surfaceの利用可能性とoperation providerの利用可能性は分離する。`open` / `create` / `sync_all` / `sync_data`のcurrent canonical providerはDarwin arm64 native AOTでのみ監査済みであり、MIR interpreter、JIT、Linux、Windows、Wasm、WASIへ証拠を外挿しない。`sync_all` / `sync_data`はFileを可変借用するだけで、成功・失敗のいずれでもcloseやconsumeを行わない。

```reml
pub type FileOptions = {
  append: bool,
  truncate: bool,
  permissions: Option<Permissions>,
}

pub type Permissions = {
  unix_mode: Option<uint>,
  windows_attributes: Option<uint>,
}

pub type FileMetadata = {
  size: uint,
  created: Option<Timestamp>,
  modified: Option<Timestamp>,
  permissions: Permissions,
}
```

公開形状を読むときは、値の生成権限も併せて確認する。

| 値 | 生成する主体 | 公開形状 |
| --- | --- | --- |
| `File` | `open` / `create`の正準provider | 内部fieldを公開しないopaque handle |
| `FileOptions` / `Permissions` | 利用者のrecord literal | 宣言した3 field / 2 field |
| `FileMetadata` | `metadata` operation | 宣言した4 fieldのreadonly snapshot |

**設定recordとmetadata。**

- `FileOptions` と `Permissions` は利用者が record literal で構築できる immutable readonly record である。`FileOptions` は `append` / `truncate` / `permissions` だけを公開し、read / write / create / create_new mode は正準 operation provider が導出する非公開状態とする。
- `FileMetadata` は `metadata` operation だけが生成できる nominal readonly snapshot record である。利用者は公開 field を読み取れるが、record literal から偽造できない。

**permissionの値域と操作前の拒否。**

- `Permissions.unix_mode` は Unix permission bit subset （0o0000〜0o7777）だけを保持し、file type bit を含めない。`UnixMode` / `WindowsAttributes` という別名は追加せず、いずれも `uint` で表す。
- `append` と `truncate` の同時指定、範囲外の Unix mode、および対象 OS で解釈できない permission field は filesystem side effect より前に拒否する。対象 OS と異なる field を黙って無視してはならない。

**同期操作と未対応プラットフォーム。**

- `sync_all` を完全同期の正準 API とし、`sync_data` は補助 API として位置付ける。
- 対象プラットフォームで提供されない操作は `IoErrorKind.UnsupportedPlatform` を返し、`target.config.unsupported_value` 診断へ接続する。

**将来の配置。**

- `File` / `metadata` / `permissions` は現時点では本章で扱うが、filesystem 固有契約の将来的な正本は `std.fs` 側で受ける余地を残す。

同期操作のborrow・Resultとtargetの既決判断は[対応する設計判断](decisions/p50-io-portable-std-test-only-002-architecture-decision.md)、本章の解放と統合は[§7](#7-リソース解放監査非同期統合)を参照する。内部RustのFileやclose、公開のconsuming Close、native tokenの検査は、それぞれの適用先で確認する。生成・移動・解放、設定の検証と失敗、公開型とtargetの実装対応は実行台帳F347で追跡する。

### 5.1 `copy` / `metadata` の現行物理 ABI

本節は、copyとmetadataの入力・返値を物理ABIへ渡すときの所有関係を扱う。公開パスと返値は[§4.1](#41-正準namespaceと互換入口)、`IoError`の生成権限と公開フィールドは[§4.2](#42-sibling-章への読み分け)を正本とする。`Result<uint, IoError>` / `Result<FileMetadata, IoError>`の失敗型と、診断へ変換した後の`Diagnostic`を区別する。

**入力と返却値の所有。** native direct-callでは入力を借用し、返却する`Result`、成功payload、失敗payloadにはReml ARCの独立ownerを持たせる。recordと子要素の関係は次の規則に従う。

- metadata / permissions の物理 accessor は record を借用し、返す子要素へ `inc_ref` した新しい owner を返す。呼出し側は `dec_ref` で解放する。
- `Result` と各 record の構築側は、aggregate への格納後に一時 owner を解放する。最終 owner の `dec_ref` が子要素を再帰的に解放する。

**scoped handleの寿命。**

- scoped `with_reader` / `with_writer` から物理 `copy` へ渡る handle は callback 中だけ借用可能である。高水準の `Reader` / `Writer` 契約と path-backed native adapter の差は、この寿命境界を越えて観測可能にしてはならない。

**時刻と公開診断。** `FileMetadata.created` / `modified`は`Option<Timestamp>`であり、未提供の時刻は`None`とする。未提供をepoch 0へ置換しない（[P12B-02の確定判断](decisions/p12b-02-file-options-metadata-first-judgment.md)）。型宣言だけで各providerが実時刻を供給済みとは判断しない。公開`Diagnostic`の完全構造と変換責務は[std.errors §8.1](../errors/reference.md#81-diagnostic-完全構造)と[§3.1](../errors/reference.md#31-intodiagnostic-trait)へ進む。

**履歴: P05時点のcarrier合意。** 次の段落・表と2項は、2026-09-04のP05証跡に対応する当時の説明として残す。「現行」「共通provider」はその記録時点を指す。旧3-field Diagnosticを、現在の公開`IoError`や完全な`Diagnostic`の定義として使わない。

> `copy` と `metadata` の公開契約は上記の高水準型を正本とする。現行 native direct-call ABI では入力を借用し、返却する `Result`、成功 payload、失敗時の診断をすべて Reml ARC の独立 owner とする。Rust strong provider と native C weak provider は、次の同じ record graph を返さなければならない。

| 値 | 物理フィールド順 | 所有権 |
|---|---|---|
| `FileMetadata` | `size`, `created`, `modified`, `permissions` | record が全子要素を retain する |
| `Permissions` | `unix_mode`, `windows_attributes` | record が全子要素を retain する |
| `Diagnostic` | `message`, `code`, `extensions` | record が全子要素を retain する |

- 現行共通 provider 契約では `created` / `modified` を `null` とする。timestamp carrier と取得意味の最終収束は型再整形フェーズで扱い、provider ごとに異なる生ポインタを公開してはならない。
- weak provider の失敗も文字列単体ではなく `message` / stable code / 空 `extensions` の診断 record を返す。strong provider は同じ外形と code を保ちながら追加の構造化 extension を保持してよい。

**現在の照合事項。** Rust strongとnative C weakの返値・エラーpayload、timestamp carrier/供給範囲、borrow/retain/releaseと入力Pathからの独立性は実行台帳F348で追跡する。上のP05履歴だけから、現在の両providerのrecord形状や内容が同じだと結論しない。

### 5.2 `reader_open` / `writer_create` の現行物理 ABI

本節は、最小ストリーム入口に渡すpathの寿命と、返却されたresourceの所有・終了を定める。公開署名と失敗型は[§4.2](#42-sibling-章への読み分け)と[既決の設計判断](decisions/p50-io-portable-std-test-only-002-architecture-decision.md)に従う。

**pathの受渡しと成功時の返却値。**

`reader_open` と `writer_create` のpath引数はcall中だけ有効なcopy値として扱い、返却handleから呼出し元の文字列bufferを参照してはならない。native providerはpathをNUL終端の一時snapshotへ検証コピーしてからファイルを開き、成功時には実ファイル資源をReml ARCのforeign-ownerへ包んだowned `Result`を返す。

- `reader_open`はbinary read、`writer_create`はbinary writeかつcreate/truncateで資源を開く。

**物理ownerとlast-drop。**

- `Result`のcopyは外側ADTとforeign-ownerを共有所有し、各ownerの`dec_ref`後、last-dropだけが資源releaseを1回実行する。
- last-dropのreleaseは対応するファイルhandleをcloseする。公開面へfd、`FILE*`、release callbackを露出しない。

ここでのcopyと共有所有は物理ABIのowner管理を述べる。sourceでのコピー可否は各公開型の契約に従い、[§5のFileの一意所有](#5-ファイルストリーム契約)と区別して読む。

**失敗payloadと安定code。**

- 空path、長すぎるpath、open/create失敗はowned `IoError` recordを持つ`Err`を返す。少なくとも`io.invalid_input`、`io.not_found`、`io.permission_denied`をstable codeとして維持する。

旧説明の次の表記は履歴として残す。現行の失敗型は上記の`IoError`であり、変換後の`Diagnostic`とは分けて扱う。

> 空path、長すぎるpath、open/create失敗はowned `Diagnostic` recordを持つ`Err`を返す。少なくとも`io.invalid_input`、`io.not_found`、`io.permission_denied`をstable codeとして維持する。

**read/writeの能力とClose。**

- `Reader` / `Writer`の高水準read/write traitと`Close`実装は別の能力である。標準file ownerは`Close`を実装し、明示closeしない場合だけARC last-dropをfallback資源回収境界とする。

pathの検証範囲、物理Resultの共有とsourceの所有規則、明示close後のalias/last-drop、`IoError`と安定診断code・targetの対応は実行台帳F349で照合する。内部bufferや生のABI表現を、そのまま新しい公開上限や構築方法にしない。

### 5.3 filesystem path操作

本節は、Pathを入力するfilesystem操作と、有限snapshot・一時directoryの契約を定める。次の署名は公開パス、引数、返値、効果を読む宣言片である。stream間のcopyとの違いと互換入口は[§4.1](#41-正準namespaceと互換入口)も参照する。

```reml
pub fn std.io.fs.atomic_replace(source: Path, destination: Path) -> Result<(), IoError> !{io, io.blocking}
pub fn std.io.fs.write_atomic(destination: Path, contents: bytes, durability: AtomicWriteDurability)
  -> Result<(), AtomicWriteError> !{io, io.blocking}
pub fn std.io.fs.with_atomic_writer<T>(destination: Path, f: (Writer) -> Result<T, IoError>)
  -> Result<T, IoError> !{io, io.blocking}
pub fn std.io.fs.copy_file(source: Path, destination: Path) -> Result<uint, IoError> !{io, io.blocking}
pub fn std.io.fs.create_dir(path: Path) -> Result<(), IoError> !{io, io.blocking}
pub fn std.io.fs.exists(path: Path) -> Result<bool, IoError> !{io, io.blocking}
pub fn std.io.fs.metadata(path: Path) -> Result<FileMetadata, IoError> !{io, io.blocking}
pub fn std.io.fs.move_path(source: Path, destination: Path) -> Result<(), IoError> !{io, io.blocking}
pub fn std.io.fs.read_dir(path: Path) -> Result<List<PathBuf>, IoError> !{io, io.blocking}
pub fn std.io.fs.remove(path: Path) -> Result<(), IoError> !{io, io.blocking}
pub fn std.io.fs.same_file(left: Path, right: Path) -> Result<bool, IoError> !{io, io.blocking}
pub fn std.io.fs.inspect_symlink(path: Path) -> Result<SymlinkInspection, IoError> !{io, io.blocking}
pub fn std.io.fs.is_safe_symlink(path: PathBuf) -> Result<bool, PathSecurityError> !{io, io.blocking, security}
pub fn std.io.fs.open_root(path: Path) -> Result<DirectoryRoot, IoError> !{io, io.blocking}
pub fn std.io.fs.open_under(root: DirectoryRoot, child: Path, options: Option<RootOpenOptions>)
  -> Result<File, IoError> !{io, io.blocking}
pub fn std.io.fs.temp_dir(prefix: string) -> Result<TempDir, IoError> !{io, io.blocking}
pub fn std.io.fs.walk(path: Path, max_depth: uint, max_entries: uint) -> Result<List<PathBuf>, IoError> !{io, io.blocking}
```

**引数の借用とsnapshot。**

全Path引数はcall中だけborrowし、Resultと成功payloadはownedで返す。`read_dir`は直下entryだけを入力directoryとjoinしたowned `PathBuf`の有限snapshotとして返し、symlinkを解決せずmetadataを暗黙取得しない。結果はPathBufの正準文字列表現による昇順へsortし、OS列挙順を公開しない。

**候補名の履歴。**

候補調査時の`std.io.fs.copy` / `std.io.fs.move`は`copy` / `move`がReml予約語でsource path segmentとして参照不能なため、正準名を`copy_file` / `move_path`へ補正する。旧候補文字列はmigration lineageにだけ保持し、呼出可能aliasとして公開しない。

この説明は候補調査時の命名判断の記録である。現在の公開パスは上の署名を正本とし、予約語・path構文は[1.1 構文](../../../spec/README.ja.md#ソースと名前)と読み合わせる。以下の箇条書きの`copy` / `move`は、それぞれ`std.io.fs.copy_file` / `std.io.fs.move_path`を指す。

**変更操作の比較。** 同じPath間の操作でも、変更の成立点と失敗時の扱いは異なる。

| 操作 | 成立する変更 | 失敗・保証の境界 |
| --- | --- | --- |
| `copy_file` | destinationへ内容を書き、成功時にbyte数を返す | atomicではなく、open後の失敗ではpartial destinationが残り得る |
| `move_path` | 同一ファイルシステムで移動先を上書きせずに移動する | 移動先の既存は `IoErrorKind.AlreadyExists`、別ファイルシステムは `IoErrorKind.CrossDevice` を返す |
| `atomic_replace` | 同一filesystemの単一rename commitで置換する | commit前failureでは両path不変。durabilityは保証しない |
| `with_atomic_writer` | 一時ファイルへ順次書き込み、コールバックと Writer のクローズが成功した後に置換する | 置換前の失敗では既存の出力先を保持する |

- `create_dir`は親を作らない非recursive操作で、既存entryを成功扱いにしない。
- `copy`はregular fileをdestinationへcreate/truncateし、成功時にbyte数を返す。atomicではなく、open後の失敗ではpartial destinationが残り得る。同一file identityはtruncate前に拒否する。
- `move`は同一filesystem内の非上書きrenameである。cross-filesystem時にcopy/deleteへfallbackせず、競合destinationを上書きしない。
- `atomic_replace`は同一filesystem内でsource regular fileをdestinationへ単一rename commitする。directory-entry置換のatomicityだけを保証し、data/metadata durabilityは保証しない。commit前failureでは両pathを変更しない。

同じ保存先への複数の置換が成立した場合は、最後に成立した版が残る。操作の開始順や呼出しの戻り順は置換の成立順と異なり得る。 [N73の採用仕様](decisions/rationale.md#n73-ファイルの直接コピー原子的置換永続化)

**存在の確認。**

`exists` は、ファイルやディレクトリがあると確認できれば `Ok(true)`、ないと確認できれば `Ok(false)` を返す。シンボリックリンクは参照先を調べ、参照先がなければ `Ok(false)` を返す。

`exists` のエラーは、権限不足を `IoErrorKind.PermissionDenied`、空のパスやNUL、ホスト形式と異なるパスを `IoErrorKind.InvalidInput`、存在確認を提供しない実行環境を `IoErrorKind.UnsupportedPlatform` で返す。実ファイルを調べるCLI実行では `--capability filesystem` を指定する。`let present = try Fs.exists(path)` と書くと確認失敗を呼出し元に伝え、確認できた結果を真偽値として使える。結果は確認時点の情報として扱う。 [N84の採用仕様](../path/decisions/rationale.md#n84-existsの欠落と確認失敗) 失敗には、調べたパスと操作名 `exists` を含める。

**metadataと削除対象。**

- `metadata`はsymlinkを追跡するowned snapshot、`remove`はfileまたはsymlinkだけの削除であり、directory treeを削除しない。
- `same_file`は両パスのシンボリックリンクを追跡し、OSが返すファイル識別情報を比較する。同じ実体を指すハードリンクや別名なら`Ok(true)`、実体が異なれば`Ok(false)`を返す。同じ表記のパスを二つ渡したときも対象のメタデータを確認する。欠落やリンク切れは`NotFound`、権限不足は`PermissionDenied`、不正な入力や他OS形式は`InvalidInput`、ファイル識別を提供しない環境は`UnsupportedPlatform`を持つ`IoError`で返す。OSの照会が失敗した場合は、失敗したパスと操作名`same_file`をエラーに含める。 [パス値の等値比較](../path/reference.md#8-値グラフと所有権)

**walkの範囲・順序・上限。**

- `walk`はroot自身を含めず、直下をdepth 1とする有限snapshotである。symlinkはentryとして一度だけ返してfollowせず、`max_depth`より深いdirectoryへ入らない。全結果を正準文字列表現の昇順へsortし、`max_entries`を超えた場合や途中の列挙失敗ではpartial listを破棄する。

**TempDirの所有と終了。**

- `TempDir`は公開readonly field `path: PathBuf`と非公開の一意cleanup tokenを持つnominal ownerである。検証済みprefixを使ってOS temporary root直下へmode 0700相当で生成し、`Close.close(self)`は子をsymlink非追跡で再帰削除して、成功・失敗のどちらでもtokenを失効させる。last-dropはbest-effort fallbackであり、process abort時のcleanupは保証しない。

#### 5.3.1 ルートを制約した読み取り

`open_root` は、呼出し側が選んだディレクトリをホストの権限で開き、所有する `DirectoryRoot` を返す。最後の所有参照を解放するとOSハンドルを閉じる。`open_under` はこのハンドルを借用し、ハンドルが指すディレクトリを基準に `child` を解決しながら、通常ファイルを読み取り専用で開く。成功後は返された `File` を `Reader` として読み、`Close` で閉じられる。CLIで実ファイルを扱うときは `--capability filesystem` を指定する。

`child` にはホスト形式で、親ディレクトリ成分を含まない相対パスを渡す。`None` および `Some(RootOpenOptions.DenySymlinks)` は、途中と末尾の両方でリンクを拒否する。`Some(RootOpenOptions.AllowWithinRoot)` は、ルート内で解決できる相対リンクの追跡を明示的に許可する。絶対リンクおよびルートを越えるリンクは許可設定でも `OutsideRoot` になる。

入力が絶対パスまたは親ディレクトリ成分を含む場合も `OutsideRoot`、リンクを禁止する設定で経路にリンクがある場合は `SymlinkForbidden`、OSの権限不足は `PermissionDenied` を返す。要求された制約を提供できない場合は `UnsupportedPlatform` を返す。Linuxでのリンク追跡には `openat2` を使う。macOSではDarwin 24.6以降の既定モードに対応する。macOSのリンク許可モードでは、ルート外と権限不足を区別できないため `UnsupportedPlatform` を返す。実ファイルを扱わない実行プロファイルやテスト用I/Oでの呼出しも `UnsupportedPlatform` を返す。 [Linuxのopenat2](https://man7.org/linux/man-pages/man2/openat2.2.html) [Apple XNUのパス解決](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/vfs/vfs_lookup.c)

`inspect_symlink` は診断用の操作で、調べた `path: Path` と、リンク先の文字列 `target: Option<string>` を含む `SymlinkInspection` を返す。最後の構成要素がリンクなら、リンク切れの場合も記録された文字列を `Some` で返す。通常の要素は `None`、欠落や検査失敗は `IoError` で返す。検査結果は呼出し時点の情報として扱う。

#### 5.3.2 リンク先の書き方を調べる

`is_safe_symlink` は、リンクをたどらずに、リンク先の文字列が条件を満たすか調べる。

| 対象・検査結果 | 返値または失敗 |
| --- | --- |
| 通常ファイル | `Ok(false)` |
| parent componentを含まない相対targetのsymlink | `Ok(true)` |
| 絶対target、またはparent traversal target | `SymlinkViolation` |
| metadata取得の失敗 | `Io` |
| providerが検査能力を提供しない | `CapabilityDenied` |

この操作はリンク先の実在性や、その先全体の安全性を保証しない。確認の後にリンクが差し替えられることもある。ディレクトリの中に限って開くには [`open_under`](#531-ルートを制約した読み取り) を使う。Windows では `CapabilityDenied` を返し、MIR では実行できない。

**共通の拒否条件。**

null、不正tag、空path、NUL、同一source/destination、directory種別違反はside effect前に`InvalidInput`へ正規化する。already-existsとcross-filesystemも現行`IoErrorKind`閉包では`InvalidInput`とし、operation/path診断metadataで区別する。

**providerとengine/target。**

初期providerはDarwin arm64 native AOTを基本supported範囲とする。公開MIRでは下記のwhole-input textと、通常ホストの`same_file`を提供する。`same_file`は実ファイルを参照しない実行プロファイルやテスト用I/Oで`UnsupportedPlatform`を返す。Wasm/WASIの`same_file`は提供元未対応のターゲット診断で実行前に拒否する。JIT、Linux、Windowsはnot-auditedとする。

操作の既決判断は[filesystem基本操作](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-001-architecture-decision.md)と[walk/TempDir/Close](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-002-architecture-decision.md)、個別のMIR whole-input範囲は[§5.4](#54-bounded-whole-input-と表示)を参照する。公開名と候補時の命名理由、regular file・symlink/同一identity・変更前拒否、snapshot/上限とcleanup owner・失敗/targetの実装対応は実行台帳F350で照合する。

### 5.4 bounded whole-input と表示

本節は、fileまたはstdinを一括して読む操作、textを書き込む操作、改行を追加しない表示を定める。各操作の入力と返値、上限の適用、handleの所有を次のように読み分ける。

| 操作 | 入力と処理 | 返値・所有の確認点 |
| --- | --- | --- |
| `read_bytes` | regular fileをbyte limit付きでEOFまで読む | 入力Pathとfile bufferから独立した`bytes` |
| `read_text` | byte取得後にBOM・不正sequence方針でdecodeする | 入力Pathとfile bufferから独立した`string` |
| `write_text` | `string`のUTF-8をopen、全量write、closeの順で書く | 入力をcall中だけ借用し、内部File ownerを外へ漏らさない |
| `read_stdin` | 現在位置からlimit付きでEOFまで一度読む | stdin handleを所有・closeしない |
| `print` | borrowed `string`をstdoutへ書く | 末尾改行を追加しない |

**regular fileの上限とdecode。**

`read_bytes` と `read_text` の実ファイル提供元は通常ファイルを読み、メタデータの事前検査と読み込み中の両方で入力バイト数を検査する。`read_bytes` の引数は `limit`、`read_text` の必須引数は `max_input_bytes` とする。上限を1バイト超えた時点で途中の入力を破棄し、`LimitExceeded` を返す。成功した `bytes` と `string` は入力のパスや読み込みバッファから独立して所有される。

`read_text` はBOMを含む入力全体が `max_input_bytes` に収まることを確認してからデコードする。上限ちょうどの入力はデコードに進む。入力が上限を超え、不正UTF-8も含む場合は、`max_input_bytes` の超過を報告する。メモリ上のI/Oフィクスチャでも同じ順序で判定する。

既定の `Auto` は先頭のUTF-8 BOMを結果から取り除く。入力 `EF BB BF 78` は `max_input_bytes: 4` なら `"x"`、`max_input_bytes: 1` なら `LimitExceeded`。空入力に対して既定設定で `max_input_bytes: 0` を指定すると空文字列を返す。厳密モードの不正UTF-8は `InvalidInput` となり、メッセージに最初の不正列の0始まりのバイト位置を示す。位置には除去したBOMも数える。

**text書込の順序と失敗。**

`write_text(path, text)` は既存ファイルを切り詰めて書く。`append_text(path, text)` は末尾に追記する。どちらもファイルが存在しなければ作成し、パーミッションの変更を指定しない。従来の3引数の書き込みやパーミッションの指定には `write_text_with_options(path, text, options)` を使う。

3つの入口は `string` のUTF-8バイト列を `write_bytes` と同じ順序で開き、バイト列をそのまま全量書き、閉じる。書き込みとcloseの両方が失敗した場合は書き込みの失敗を優先する。入力のパス、文字列、オプションは呼び出し中だけ借用する。

**stdinと改行なしの表示。**

`read_stdin`は現在位置からEOFまで一度だけ読み、同じlimit超過規則を適用するがstdin handleを所有・closeしない。`limit == 0`は有効であり、空入力だけが成功する。`print`はborrowed `string`をstdoutへ書き、`println`と異なり末尾改行を追加しない。

**nativeと限定MIR slice。**

Darwin arm64 native AOTでは上記whole-input APIを個別検証する。公開MIR engineは
`read_text`、`write_text`、`append_text`、`write_text_with_options`、`decode_options_default`を`filesystem` capability下で実装し、
UTF-8、append／truncate、入力上限、存在しないfile、不正UTF-8、書込不能先、不正pathをAOTと同じ
`Result`意味で返す。capability拒否はhost I/O前に`execution.capability.denied`とし、fileを作成しない。
公開 MIR ではバイト列の一括入出力も利用できる。実ファイルの `read_bytes` は `io.fs.read@stable`、`write_bytes` は `io.fs.write@stable` を個別に検査する。テスト用の仮想ファイルを指定した場合はその提供元だけを使う。バイト列には UTF-8 の検査や改行の変換を行わない。[WAV の入出力例](../../../tools/reml/tests/fixtures/audio/pair.reml)では公開 AOT でも関数の `@requires_capability` で同じ権限を明示している。
Linux arm64 GNU の LLVM AOT でも、`read_bytes` は通常ファイルの一括読み取りに対応する。WAV を使った試験で上限ちょうど、1バイト超過、ディレクトリの拒否、権限不足を検査する。この範囲にディレクトリ操作、メタデータ取得、監視、非同期 I/O は含めない。

Linux と Windows の現行 native `read_text` は、有効な引数に対して `IoErrorKind.UnsupportedPlatform` を返す。入力ファイルが存在する場合も同じで、ファイルは開かない。

**WASI候補とresource操作の境界。**

WASI commandでは `print`、`println`、`eprintln`、`read_stdin` をWASI 0.2の標準ストリームに接続する。`read_stdin` はプログラムが呼び出した時点から入力を読み、空入力と上限超過を区別する。filesystem-backed read、walk、TempDir、generic closeはWasm/WASIでstable unsupportedとする。 [実行時の権限と標準ストリーム](../../../compiler/backend/wasm/reference.md#5-wasi-02-command-contract)

上限は入力byte、decode後の値、処理中の割当を分けて確認する。上記のMIR sliceの値・失敗・capabilityと、nativeのstreaming中の上限・OS資源の解放は、それぞれの経路で照合する。decode設定とcodecは[§6.2](#62-text-options-defaultの現行物理abi)・[§6.4](#64-text-stream-codecの現行物理abi)、write_bytesとの関係は[§6.8](#68-移植的stream操作とpath一括write)へ進む。

whole-inputの既決判断は[read/print/stdin](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-002-architecture-decision.md)と[write_text](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-004-architecture-decision.md)を参照する。上限・BOM/不正列・失敗時の状態/診断、MIRのhost処理とcapability、owner/targetの実装対応は実行台帳F351で追跡する。

### 5.5 CSV・JSON・バイナリの読み書き

`Reader` から読んで値にする操作と、値を `Writer` へ書く操作を定める。形式の規則、上限、`Endian` や `CsvOptions` などの型は [`std.encode`](../encode/reference.md) に従う。エラーの `code` も `std.encode.*` を使う。

```reml
type CsvReader

pub enum CsvReadMode = FailFast | RecoverRecord

pub type CsvReadError = {
  byte_offset: Option<uint>,
  can_continue: bool,
  code: string,
  message: string,
  record_number: Option<uint>,
}

fn std.io.csv.reader(reader: Reader, options: CsvOptions = CsvOptions.default()) -> CsvReader
fn std.io.csv.reader_with_mode(reader: Reader, options: CsvOptions, mode: CsvReadMode) -> CsvReader
fn std.io.csv.read_record(reader: &write CsvReader) -> Result<Option<List<string>>, CsvReadError> !{io, io.blocking, write}
fn std.io.csv.write_record<W: Writer>(writer: &write W, fields: Iter<string>, options: CsvOptions = CsvOptions.default()) -> Result<(), EncodeError> !{io, write}
fn std.io.json.read<R: Reader>(reader: &write R, options: JsonDecodeOptions = JsonDecodeOptions.strict()) -> Result<Json, DecodeError> !{io, read, write, panic}
fn std.io.json.write<W: Writer>(writer: &write W, value: Json, options: JsonWriteOptions = JsonWriteOptions.compact()) -> Result<(), EncodeError> !{io, write}
fn std.io.binary.read<T: BinaryDecode, R: Reader>(reader: &write R, endian: Endian) -> Result<T, DecodeError> !{io, panic, write}
fn std.io.binary.write<T: BinaryEncode, W: Writer>(writer: &write W, value: T, endian: Endian) -> Result<(), EncodeError> !{io, mem, panic, write}
```

`&write R` と `&write W` は、操作が終わるまで資源を借りることを表す。呼び出しでは `Binary.read(file, Endian.Big)` のように値をそのまま渡し、続けて同じ資源を使える。`File`、`std.io.reader_open` などで得た `Reader` と `Writer`、`with_reader` と `with_writer` の中で借りた資源、自作の型のどれも渡せる。

`csv` と `json` の操作は AOT だけで使える。`binary` の2つは MIR でも使える。

#### 5.5.1 CSV を読む

`options` を省くと、区切り文字は `,`、引用符は `"` で、CRLF を許可する。レコードは1 MiB、フィールドは256 KiB、フィールドの数は1,024 を上限とする。

delimiter と quote は、互いに異なる1バイトの ASCII 非制御文字でなければならない。record の解釈と失敗は次に従う。

| 入力・状態 | 結果 |
| --- | --- |
| quote で囲んだ field 内の `""` | 1個の quote として読む。 |
| 引用符で囲んだ field 内の区切り文字・改行 | field の内容として保持する。 |
| 引用符の外側の LF、または許可されている CRLF | record の終端とする。 |
| 空行 | 1個の空 field とする。 |
| 末尾に改行のない完全な record | `Ok(Some(fields))` を返す。 |
| 正常な入力終端 | 繰り返し `Ok(None)` を返す。 |
| 閉じていない quote、単独の CR、引用されていない field 内の quote、閉じた quote の直後の余分な文字、各上限の超過 | 失敗を返して読み取りを終了する。 |
| 失敗による終端後 | `Err` の `code` に `std.encode.csv.reader_terminal` を設定する。 |

`CsvReader` は入力 `Reader`、カーソル、設定、終端状態を所有する一意の可変リソースである。LLVM native AOT では `std.io.reader_open` で得た `Reader` を渡して読み取れる。ABI handle は解放済みの handle、二重解放、異なる種類の handle を拒否する。

`reader` は `FailFast` で読み始める。最初の読み取り・解析エラーを返し、失敗による終端に移る。`reader_with_mode` に `RecoverRecord` を指定した場合は、上限内でレコードの境界を確定でき、フィールドのUTF-8だけが不正なとき、そのレコードのエラーを返して次に進む。引用符内の改行は境界の判定に使わない。回復中もレコードのバイト数、フィールドのバイト数と個数を検査する。構文・上限・読み取りの失敗が見つかった場合は読み取りを終了する。 [CSVの改行と引用符](https://www.rfc-editor.org/rfc/rfc4180.html#section-2)

`CsvReadError.code` は失敗の種類を示し、`message` はその詳細を示す。`record_number` は1から始まり、読み飛ばしたレコードも数える。`byte_offset` は入力の先頭を0とし、引用符の二重化や改行を含む元のバイト位置を示す。読み取り開始前の設定エラーでは、どちらも `None` を返す。`can_continue` が `true` のときは次のレコードか正常なEOFへ進める。失敗による終端後は失敗したレコード番号と位置を返す。`Table.from_csv` と `Table.from_csv_with_header` は最初の失敗を返し、全件が有効な場合に完成したテーブルを返す。

#### 5.5.2 書き込みと、JSON・バイナリの契約

- `csv.write_record` は、区切り文字、引用符、CR、LF を含むフィールドを引用符で囲み、中の引用符を二重にする。行の終わりは LF である。
- `json.read` は、`Reader` の終わりまでを `max_input_bytes` 以内で読み、UTF-8 を検証してから値にする。入力の一部だけを値にして返すことはない。1つの `Reader` から続けて複数の JSON は読めない。
- `binary.read` は、型ごとに決まった長さのバイト列を読む。
- 書き込む3つの操作は、値をすべてバイト列にし、上限を確かめてから `Writer` へ渡す。変換に失敗したときは何も書かない。`Writer` が途中で失敗したときは、それまでに受け取った分が残る。
- 読み込みに失敗しても、読んだ分は `Reader` に戻らない。

`Reader` と `Writer` の失敗は、次の `code` にし、`message` に `IoError` の説明を入れる。

| 操作 | `code` |
| --- | --- |
| `csv.write_record` | `std.encode.csv.write_failed` |
| `json.read` | `std.encode.json.read_failed` |
| `json.write` | `std.encode.json.write_failed` |
| `binary.read` | 値の途中で入力が終わったときは `std.encode.binary.unexpected_eof`、ほかは `std.encode.binary.read_failed` |
| `binary.write` | `std.encode.binary.write_failed` |

`binary.read` は `u8`、`u16`、`u32`、`u64`、`i8`、`i16`、`i32`、`i64`（`int`）を読める。`binary.write` は、これらと `bytes` を書ける。`bytes` は長さを付けず、そのまま書く。自作の型は [`BinaryDecode` と `BinaryEncode`](../encode/reference.md#ポータブル-codec) を実装すると使える。

```reml
use std.io.binary as Binary

fn write_header<W: Writer>(writer: &write W, size: u32) -> Result<(), EncodeError> {
  let _ = try Binary.write(writer, 1 as u16, Endian.Little)
  Binary.write(writer, size, Endian.Little)
}
```

## 6. バッファ・text stream・watcher

本節は、バイト列の読み取りを補助するバッファ、文字列へ変換する codec、ファイル変更を通知する watcher の公開 API を扱う。まず操作と入力型の宣言を示し、その後で利用条件と詳細の参照先を整理する。次の宣言は、呼出し手順を示す実行例ではない。

```reml
type BufferedReader<R: Reader>
fn buffered<R: Reader>(reader: R, capacity: int) -> Result<BufferedReader<R>, { cause: IoError, reader: R }>
fn read_line<R: Reader>(reader: &write BufferedReader<R>) -> Result<Option<string>, IoError> !{io, io.blocking, read, write, panic}

fn decode_stream(reader: &write Reader, options: TextDecodeOptions) -> Result<string, Diagnostic> !{io, io.blocking, write}
fn encode_stream(writer: &write Writer, text: string, options: TextEncodeOptions) -> Result<int, Diagnostic> !{io, io.blocking, write}

type Watcher
type WatchStop
type WatchEvent = Created(Path) | Modified(Path) | Deleted(Path) | RescanRequired(List<Path>)
fn watch(paths: List<Path>, callback: (WatchEvent, WatchStop) -> () !{io, io.blocking, write}) -> Result<Watcher, IoError> !{io, io.blocking}
fn watch_with_limits(paths: List<Path>, limits: WatchLimits, callback: (WatchEvent, WatchStop) -> () !{io, io.blocking, write}) -> Result<Watcher, IoError> !{io, io.blocking}
fn dispatch_watcher(watcher: Watcher, timeout_ms: uint) -> Result<bool, IoError> !{io, io.blocking, write}
fn request_watch_stop(stop: WatchStop) -> Result<(), IoError> !{io}
fn close_watcher(watcher: Watcher) -> Result<(), IoError> !{io, io.blocking}
```

```reml
pub type BomHandling = Auto | Require | Ignore
pub type InvalidSequenceStrategy = Error | Replace

pub type TextDecodeOptions = {
  buffer_size: int,
  bom_handling: BomHandling,
  invalid_sequence: InvalidSequenceStrategy,
  max_output_bytes: Option<uint>,
}

pub type TextEncodeOptions = {
  buffer_size: int,
  include_bom: bool,
}

pub type WatchLimits = {
  event_queue_capacity: uint,
  exclude_patterns: List<string>,
  max_depth: Option<uint>,
  max_events_per_second: Option<uint>,
}
```

**操作と入力設定の対応**

| 用途 | 操作・入力設定 | 結果と詳細の参照先 |
| --- | --- | --- |
| バッファを介して1行ずつ読む | `buffered` に元の `Reader` と `capacity` を渡し、`read_line` で読む | 構築に失敗すると原因と元の `Reader` を返す。行読み取りの失敗は `IoError`。 [容量と所有権](#63-buffered--read_lineの現行物理abi) |
| ストリームと文字列を相互変換する | `decode_stream` に `TextDecodeOptions`、`encode_stream` に `TextEncodeOptions` を渡す | 成功値はそれぞれ `string` と書込み byte 数の `int`、失敗は `Diagnostic`。[既定値は§6.2](#62-text-options-defaultの現行物理abi)、BOM・不正列・借用・失敗は[§6.4](#64-text-stream-codecの現行物理abi) |
| パスの変更通知を受け、監視を終了する | `watch` または `watch_with_limits` で監視を登録し、`dispatch_watcher` で通知を受け取る。解放には `close_watcher` を使う | 通知内容は `WatchEvent`、監視操作の失敗は `IoError`。 [配送と終了](#61-buffered--print--watcher-の役割分担) |

`capacity` は `BufferedReader` の容量、`buffer_size` は codec の処理バッファの設定である。監視の待ち行列・頻度・深度・除外パターンは `WatchLimits` に指定する。

**バッファの利用条件と codec の診断**

- `buffered` は `effect {mem}` を要求し、`BufferedReader` の容量・使用量は `IoContext.buffer` に記録される。
- `decode_stream` / `encode_stream` の失敗値は `Diagnostic` とする。`decode_stream` の不正UTF-8では `code` に失敗種別、`primary.start.byte` に読み取り開始からの不正バイト位置を入れる。

### 6.1 `buffered` / `print` / `watcher` の役割分担

バッファ、文字コード変換、変更通知を利用するときは、表示・診断・通知配送を担当する次の API と合わせて読む。

- `buffered` は I/O バッファの意味論を扱い、表示整形の責務は持たない。
- `decode_stream` / `encode_stream` は text 境界だが、error 表示そのものは診断の出力と `std.io.print` を参照する。

表示と診断は [§5.4](#54-bounded-whole-input-と表示) と [診断の出力](../../../runtime/reference/diagnostics-audit-capabilities.md) を参照する。

**ファイル監視の配送と終了**

- `watch` と `watch_with_limits` は開始時に `io.watch@beta` 以上の許可を要求する。許可不足は `IoErrorKind.PermissionDenied`、ホストが監視を提供できない場合は `IoErrorKind.UnsupportedPlatform` を返す。Remlからは LLVM native AOT で利用でき、CLIでは `reml run --capability io.watch` で許可を付与する。
- `event_queue_capacity` は待機中の通常通知の件数上限、`max_events_per_second` は直近1秒間に配送する通常通知の件数上限とする。指定する値は1から4,294,967,295までとする。`watch` の既定は待機1024件、頻度制限なし。待ち行列で隣り合った同一パスの `Modified` は1件にまとめる。深さの上限は0から255、`None` は深さ制限なしとし、`exclude_patterns` はglobで指定する。
- OSまたはRemlの待ち行列で取りこぼしを検出すると `RescanRequired(roots)` を保持する。古くなった待機中の通知を捨て、その範囲も再走査対象に含める。影響範囲が分かる場合は該当する監視ルート、分からない場合はすべての監視ルートを示す。通常通知の上限とは別に保持し、次にコールバックを呼べる時点で優先して配送する。回復可能な取りこぼしの後も監視を続ける。
- `watch` と `watch_with_limits` は直接呼び出してコールバックを登録する。登録時にコールバックの効果が `io`、`io.blocking`、`write` の範囲に収まることを検査する。
- `dispatch_watcher` は登録したスレッドで1件を待ち、その場でコールバックを実行して `Ok(true)` を返す。期限切れか停止済みの場合は `Ok(false)` を返す。`timeout_ms = 0` は待たずに確認する。配信済みのイベントを非同期ストリームなどで扱う場合は、[`std.concurrency`](../concurrency/reference.md#4-下位章の見取り図) を参照する。
- `close_watcher` は新しい通知の受付を止め、待機中の通常通知と再走査通知を破棄し、実行中のコールバックがあれば完了を待って資源を解放する。完了した監視の再終了は成功する。コールバックは受け取った `WatchStop` で `request_watch_stop` を呼び、自身の完了待ちをせずに停止を要求できる。

実装との照合では、公開 `WatchLimits` と内部設定、capability 名・stage、codec の返却型・診断、およびバッファの失敗分類を実行台帳の F352で追跡する。公開契約と各 engine / target の対応状況は、それぞれの検証範囲に即して確認する。

### 6.2 text options defaultの現行物理ABI

この節は、[§6の公開入力型](#6-バッファtext-streamwatcher)と、既定値を返す関数の内部表現を対応付ける。表のフィールド順とtagは物理ABIの説明として読む。

**既定値を返す record**

`decode_options_default`と`encode_options_default`は、単一の整数sentinelではなく、全既定値を子ownerとして保持するowned Reml recordを返す。

| 値 | 現行物理フィールド順 | 既定値 |
|---|---|---|
| `TextDecodeOptions` | `buffer_size`, `bom_handling`, `invalid_sequence`, `max_output_bytes` | `16384`, `Auto(0)`, `Error(0)`, `Option.None` |
| `TextEncodeOptions` | `buffer_size`, `include_bom` | `16384`, `false` |

**利用者が構築する入力と enum**

P13-009判断により`buffer_size`を公開input recordへ含める。両optionsは利用者が構築可能なreadonly recordであり、codec入口が範囲を検証する。

`BomHandling.Auto`、`BomHandling.Require`、`BomHandling.Ignore` の内部タグは順に0・1・2。`InvalidSequenceStrategy.Error`、`InvalidSequenceStrategy.Replace` の内部タグは順に0・1。公開enumを整数で偽造することはできない。

表の `Auto(0)` / `Error(0)` は、constructorと物理tagの対応を示す。整数を公開enumの代わりに渡す書式ではない。`buffer_size` の受理範囲と補正、BOM・不正列の扱いは[§6.4](#64-text-stream-codecの現行物理abi)を参照する。

**共有・解放と carrier の同期**

recordのcopyは`inc_ref`、last-dropは`dec_ref`による再帰解放とする。

nativeの旧整数field carrierと正準ADT carrierの同期はP13-009 I3で実装・検証し、契約生成だけでruntime同等性を宣言しない。実施時点の判断と検証範囲はP13-009の完了判定を参照する。

### 6.3 `buffered` / `read_line`の現行物理ABI

**型引数に必要な Reader の証拠**

`BufferedReader<R>`の型適用には`R: Reader`の証拠が必要である。具体型では対応するimpl、genericでは当該型変数のbound、動的`Reader`ではそのtrait値の契約を使用する。

alias、入れ子の型、引数・戻り値・局所注釈でも制約を省略しない。別の型変数のReader boundを流用してはならない。関数のinline bound (`<R: Reader>`) はwhere節と同じ義務として呼出し元へ伝達する。

**read method の選択と内部 record**

`buffered<R: Reader>` は利用者が実装した Reader も受け取る。Darwin arm64 の LLVM AOT では、選択された `read` メソッドを呼ぶコールバックを `reml_std_io_buffered_with_reader_v3` に渡す。成功値は Reader、正規化済みの容量、コールバック、型付き ABI の識別子を持つ ARC レコードである。`read_line` は `reml_std_io_read_line_v2` を呼び、コールバックには呼び出し中だけ有効な `Buffer<u8>` の書き込み借用を渡す。

generic関数ではcallbackがtrait辞書を保持し、生成元の関数から戻った後も正しい実装を呼べる。callbackはReaderのreadを明示的に選択し、同名methodを持つ別traitや追加のgeneric boundを候補に混ぜない。

このReader制約は標準ライブラリの宣言元に結び付く。同名の利用者traitを宣言しても標準Readerを実装したことにはならず、契約由来の型引数制約やcallbackの参照先は変わらない。

レコードの各フィールドはランタイム内部に閉じる。旧ランタイム入口が扱うレコードには、FILE 専用の2フィールド形式と、旧コールバックを持つ3フィールド形式がある。

**容量の正規化と生成時の所有権**

| 指定した `capacity` | 生成結果 |
| --- | --- |
| 負数 | `Err({ cause, reader })`。`cause.kind` は `InvalidInput`。 |
| 0以上4096未満 | 容量4096へ正規化した成功record |
| 4096以上1048576以下 | 指定容量を保持した成功record |
| 1048576超過 | `Err({ cause, reader })`。`cause.kind` は `LimitExceeded`。 |

容量の検査は読み取りの前に行う。成功時は `BufferedReader` に、失敗時は `Err` の `reader` フィールドに元のReaderの所有権を移す。直接渡したReaderの束縛は呼び出しで消費する。失敗値から取り出したReaderは同じ入力位置で `buffered` に渡し直せる。失敗値を破棄した場合も、最後の所有者がReaderを一度だけ解放する。スコープ付きReaderの借用は失敗値に格納しても元のスコープに従う。

- 成功recordは`reader`をretainする。呼出し元のreader ownerを先にdropしても資源は有効であり、buffered ownerのlast-dropで初めてreaderをreleaseする。
- record copyは`inc_ref`、last-dropは`dec_ref`によるreader・capacity・callbackの再帰解放とする。callbackが保持するtrait辞書も最後のclosure ownerとともに解放する。

`reml_std_io_buffered_with_reader_v3` は、失敗時に `cause`、`reader` の構造順でエラー値を返す。`cause` は構造順の `IoError`。失敗値には元の Reader を保持する。 [構築失敗時の採用仕様](decisions/rationale.md#n74-bufferedの構築に失敗したときのreader所有権)

**1行の読み取りと返却文字列の寿命**

- `read_line`は`BufferedReader`をcall中だけ可変借用し、現在位置から1行を読み取る。返却値は内部bufferへのaliasではなく、独立所有される`Result<Option<string>, IoError>`である。
- LFは返却文字列から除外し、CRLFでは直前のCRも除外する。空行は`Some("")`、データを伴わないEOFは`None`、末尾改行のない最終行は`Some(line)`とする。
- 単一行は1048576 byteを上限とし、超過はLimitExceeded、不正UTF-8はInvalidInputを返す。FILE経路の基盤read失敗は`io.read_error`へ変換し、利用者Readerの`Err`はpayloadを変更せず返す。callbackの返却byte数が渡したbuffer長を超えた場合はInvalidInputとする。
- `read_line` は Reader が起こした `panic` を伝播する。`buffered` は Reader とコールバックを保持する構築処理であり、読み取りを実行しない。
- 各`Some(string)`はreadごとに新しいownerを持つ。後続の`read_line`、`BufferedReader`のdrop、内部buffer再利用によって、すでに返した文字列の内容や寿命を変えてはならない。

MIRでも `reader_open` で開いた `Reader` を `buffered` に渡し、`read_line` で読み取れる。`a\r\n\r\nb` を渡すと `Some("a")`、`Some("")`、`Some("b")`、`None` の順に返る。

**スコープ付きの行の走査。** `with_lines` は読み取り用にファイルを開き、各行を要求されたときに読み、コールバックの終了時に閉じる。行の文字列、空行、EOF、UTF-8 および1行のバイト上限は `read_line` と同じ契約に従う。開けなければコールバックを呼ばずに `Err` を返す。途中の読み取りに失敗した場合はその回に `Err` を一度返して走査を終える。コールバックから行の文字列を返せる。ファイルを参照するイテレーターやそれを捕捉したクロージャーの利用範囲はコールバック内に限る。コールバックで `try` により早期に戻った場合も `with_reader` と同様に解放する。 [書き込みと行の走査の実行例](../../../docs/examples/file_io/text_file/main.reml)

`with_stdin_lines` は標準入力の行イテレーターをコールバックへ渡す。行は要求されたときに読み取り、空行、CRLF、末尾に改行がない行、UTF-8 と1行の上限には `read_line` の規則を適用する。読み取りに失敗した場合は操作 `read_line`、パス `None` の `IoError` を一度返して走査を終える。

コールバックを抜けると標準入力の借用を解放する。未読の行は、その後の `with_stdin_lines` から読める。同時に `with_stdin_lines` を再び呼ぶと操作 `with_stdin_lines`、パス `None` の `Err(InvalidInput)` を返す。行から得た文字列はコールバックの外へ返せる。公開 MIR の通常ホストと Darwin arm64 の LLVM AOT で使え、ファイルシステム権限の付与は不要。 [電卓の実行例](../../../docs/examples/parsing/calculator/main.reml)

既定record・enum carrier、容量と行長の境界、callbackの失敗・所有権、各engine / targetでの対応の照合は実行台帳のF353で追跡する。P05/P13/P50の過去の検証結果と、現在のsource・実行で確認した範囲を区別する。

### 6.4 text stream codecの現行物理ABI

この節は、[§6のcodec宣言](#6-バッファtext-streamwatcher)について、入力設定の検証、変換結果、失敗時の扱いと資源の寿命を定める。[既定値と公開入力recordは§6.2](#62-text-options-defaultの現行物理abi)を参照する。

| 操作 | 成功値 | 読書きする範囲 |
| --- | --- | --- |
| `decode_stream` | 独立所有の `string` | Readerの現在位置からEOFまで |
| `encode_stream` | 書込みbyte数の `int` | Writerの現在位置へ、指定時のBOMとtextを書き、flushまで行う |

**共通する入力の借用と返却値の所有権**

`decode_stream` / `encode_stream`のReader、Writer、options、textはcall中だけ借用し、返却Resultから入力ownerを参照しない。成功payloadと失敗Diagnosticは独立したowned Reml ARCとし、入力ownerは正常・失敗のどちらでも呼出し元が引き続き所有する。

**処理バッファの設定と副作用前の検証**

- `buffer_size`は0〜1048576を受理し、0〜255は実効256へ補正する。Rust/nativeとも上限超過を入力確保・read・BOM出力・write・flushより前に拒否し、空textでも検証する。Rust facadeは既存UnicodeResultに`IoErrorKind::InvalidInput`の原因を保持し、nativeは`io.invalid_input`を返す。

`max_output_bytes` は復号した `string` 全体のUTF-8バイト上限である。`Option.None` なら呼び出し元による総出力上限を設けない。`Some(0 as uint)` は空の結果だけを許す。除去したBOMは数えず、各U+FFFDは3バイトと数える。上限に収まらない場合、`decode_stream` は `io.limit_exceeded` の診断を返す。`read_text` では `LimitExceeded` のメッセージに `max_output_bytes` を示す。引数 `max_input_bytes` の超過時にも `LimitExceeded` を返し、メッセージには `max_input_bytes` を示す。

**decode：BOMと不正UTF-8の扱い**

- `decode_stream`はReaderの現在位置からEOFまで順次読む。1回の読み込み上限は実効`buffer_size`の256〜1048576バイトである。チャンク終端の未完列を次回へ引き継ぐ。エラーが確定した時点で読み込みを終了する。`Auto`は先頭BOMを除去し、`Require`は欠落を`text.decode.missing_bom`とし、`Ignore`はBOMを通常のUTF-8として維持する。
- 不正UTF-8を`Error`で検出した場合は`text.decode.invalid_utf8`のowned Diagnosticを返す。`primary.start.byte` は読み取り開始位置を0とする最初の不正列のバイト位置であり、除去したBOMの3バイトも数える。`Replace` は不正なUTF-8の最大部分列ごとにU+FFFDを一つ出力し、復号した文字列全体を返す。
- MIRでは `std.io.with_reader` のスコープ内で `decode_stream` を利用できる。LLVM AOTでも同じ書き方で、復号結果と診断のバイト位置を確認できる。

**encode：書込みとflushの成功値**

- `encode_stream`はWriterの現在位置へ、指定時のUTF-8 BOMとtext本体をchunk単位で書き、flushまで成功したbyte数をowned整数payloadとして返す。

**共通する失敗と解放責任**

- Reader/Writer種別、options layout、範囲、text shapeが不正なら`io.invalid_input`、read/write/flush失敗は`io.read_error` / `io.write_error`へ正規化する。
- codecはReader/Writerをcloseしない。資源は呼出し元ownerまたはそれを保持するaggregateのlast-dropで解放する。

**公開契約とRust高水準providerの差・履歴**

- Rust高水準providerの`encode_stream`が返す`()`と正準契約のbyte数との差はP50関数差分で収束する。P05では現行source contractの`int`とdirect-call ABIを維持し、所有権だけを確定する。

P05時点の所有契約と検証範囲はcodec lifecycle証跡を参照する。現在の返却型・不正列置換・構造化診断、借用/owner・全engine / targetの照合は実行台帳のF354で追跡し、当時の検証結果を現在の全面対応へ読み替えない。

### 6.5 scoped reader/writerの現行物理ABI

この節のforeign owner・payload・descriptorの説明は、native direct-callの物理ABIを対象とする。公開MIR engineのscope失効は、末尾の対照表と[公開MIR scoped copy slice](#10-公開mir-scoped-copy-slice)を合わせて読む。

`with IO.with_reader(src) as reader, IO.with_writer(dst) as writer { ... }` は、既存のコールバック呼び出しを入れ子にした形へ展開する。例では読み取り元、書き込み先の順に開き、取得済みのファイルを逆順に閉じる。途中の呼び出しが失敗した場合にも、外側の呼び出しが自分のファイルを閉じる。 [構文仕様](../../../spec/values/expressions.md#複数の呼び出しをまとめる-with) · [ファイル連結の実行例](../../../docs/examples/file_io/join_files/main.reml)

**nativeのcallback終了とResultの移送**

`with_reader` / `with_writer`はpathとclosureをcall中だけ借用し、実ファイルを`REML_TAG_FOREIGN_OWNER`へ載せてclosureへ1引数で渡す。

closureから正常Resultまたは`Err`を受け取った後、scope側がresource payloadを失効させ、descriptorをちょうど1回closeする。クローズが成功すればclosureのowned Resultをそのまま呼出し元へ移送する。クローズだけが失敗すれば、その失敗を `Err` で返す。closureが返した `Err` とクローズ失敗が重なれば、元の `IoError` の分類や文脈を保ち、クローズ失敗の分類を `message` に追記する。 P05のscoped resource判断 [N77の設計決定](decisions/rationale.md#n77-リソースの寿命と解放)

コールバックが Reml の `panic` を報告した場合は、コールバック内の後始末が完了してからファイルを閉じる。クローズも失敗した場合は、元の中断理由を主診断に保ち、クローズ失敗を `details.cleanup_failures` に加える。ネイティブ AOT の `reml_io_with_reader_propagating` と `reml_io_with_writer_propagating` は、残った一時戻り値を解放して呼び出し元へ戻る。呼び出し元は panic の発生を検査し、自分の後始末を実行する。従来の C ABI の入口は、同じ解放を行ってから失敗を報告して終了する。 [後始末の契約](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)

LLVM のネイティブ実行では、ワーカーで実行中のタスクが `Task.cancel` の要求をループの先頭とスコープ付き I/O の出入りで検出できる。検出したタスクは到達済みの `defer` を実行し、スコープ側がハンドルを失効させてファイルのクローズを一度試みる。`Task.result` は後始末が終わってから `Err` を返す。エラーの分類は `AsyncErrorKind.Cancelled`、メッセージは最初の取消し理由となる。クローズも失敗した場合は、エラーの `cause` にその失敗を保持する。 [タスク待機の契約](../concurrency/reference.md#9-stdconcurrencytask-task--taskscope-契約)

**借用の範囲**

- ソースのコールバック引数はスコープ付きの借用である。借用を戻り値、レコードのフィールド、スコープの外で呼べるクロージャなどに保持して返すと、型検査が `ownership.scoped_io.borrow_escape` を報告する。コールバック内で借用を使って得たデータや、別に開いて所有するReader/Writerは返せる。
- 配布パッケージの公開関数へ借用を渡す場合、呼び出し側の型検査は発行時に検査した引数ごとの契約を使う。借用が戻り値に残るときは、タプルの要素や和型の中など、値の位置を追跡する。借用を含まない要素はコールバックから返せる。呼び出し先が借用を保持しないことを確認できない場合は、借用を渡す箇所を診断する。実行コードをリンクするときは、契約に記録したコードのSHA-256を照合する。
- 実行時にも、C ABIなどからスコープの外に残ったcarrierのresource payloadをnullにする。失効後の `copy` / `decode_stream` / `encode_stream` は `io.invalid_input` を返す。carrierの参照カウントと実ファイルの寿命は個別に管理する。

**copyの解放担当と、生成・呼出しの失敗**

- `copy`はscoped Reader/Writerを受けた場合、現在位置から読書きしてflushするがcloseしない。scopeを持つ`with_reader` / `with_writer`だけがcallback終了時にcloseする。path同士を受ける互換ABIは従来どおり内部でopen/closeする。
- pathまたはclosureの型不正、closureのnull返却、scope外resourceは`io.invalid_input`、open/create失敗は`io.not_found` / `io.permission_denied` / `io.invalid_input`へ正規化する。

**nativeと公開MIRの出口・失効保証**

- scoped I/O が受け取れる失敗は、コールバックから戻った時点で判定する。他のランタイム入口がプロセスを即座に終了させる場合は、scoped I/O へ制御が戻らない。公開MIR engineのpanic・engine診断時の失効保証は第10節のactive-handle registryが担う。

| 対象と出口 | 失効・回収の説明 | 結果・対応する参照先 |
| --- | --- | --- |
| native：正常Result / callback `Err` | scope側がpayloadをnullにし、descriptorをちょうど1回closeする | callbackのowned Resultを呼出し元へ移送する。本節のnative ABIを参照 |
| native：コールバックが報告した Reml の panic | payload を失効させ、descriptor を閉じる | AOT は呼び出し元の後始末に進み、従来の C ABI の入口は終了する |
| 公開MIR：正常終了、`Err`、`panic`、取消し、実行診断 | スコープのハンドルを登録から外し、実ファイルのクローズを一度試みる | クローズの成否とコールバックの結果の組み合わせは[公開 MIR のスコープ付きファイル I/O](#公開-mir-のスコープ付きファイル-io)を参照 |

現在のproviderと公開MIRを照合する課題は実行台帳のF355で追跡する。MIRで結果・scope外拒否・ファイルへの副作用を確認しても、それだけでnativeのclose回数やARCのowner収支を検証したことにはならない。

### 6.7 動的Reader/Writerのtrait method ABI

この節は、[§5.2で生成する動的resource](#52-reader_open--writer_create-の現行物理-abi)の4 methodを扱う。次節のstream関数とは、入力Bytesを更新するか、新しいBytesを返すか、部分成功をどう扱うかを区別して読む。

**標準implへの接続と、内部helperの非公開性**

`reader_open` / `writer_create`の動的resourceは、公開Reader/Writer traitの標準実装を持つ。通常のmethod呼出しと制約付きgeneric関数から同じproviderへ接続する。

実装symbol `reml_std_io_reader_{read,read_exact}_v1` / `reml_std_io_writer_{write,flush}_v1`は内部helperであり、利用者ソースからの直接呼出しや関数値参照には公開しない。公開APIの追加として数えない。

| method | 成功時に扱う値 |
| --- | --- |
| `read` | 渡されたBytesの長さを保って内容を更新し、実際に読んだbyte数を返す |
| `read_exact` | 指定byte数の独立所有Bytesを返す |
| `write` | 部分writeを許し、実際に書いたbyte数を返す |
| `flush` | bufferをflushして `Ok(())` を返し、resourceはcloseしない |

**共通する借用・返却ownerと効果**

- resourceと入力Bytesはnative callの間だけ借用する。返却Resultは独立したReml ARC ownerであり、空の成功値や失敗値も割当を伴い得る。effectは`io`・`write`を保持する。

**読み取り：Bytesの更新と独立所有の返却値**

- `read` は `Buffer<u8>` を書き込み借用し、バッファの長さ以内を読む。戻り値が `Ok(n)` のとき、取得したバイトを範囲 `[0, n)` に格納し、長さと未使用の末尾を保つ。EOF と空バッファはいずれも `Ok(0)` になる。空バッファは入力を進めない。
- `read_exact`は指定byte数の独立所有Bytesを返す。負のsizeは入力を進めずInvalidInputとする。必要byte数を満たす前のEOFはUnexpectedEofとし、`IoError.read_exact_eof` に要求数と読み取り済みバイト列を保持する。失敗までに読み取った入力は巻き戻さない。size 0の成功も空Bytesのownerを返す。

**書込み・flushとscope退出後の検査**

- `write`は実際に書き込んだbyte数を返し、部分writeを許す。空Bytesは`Ok(0)`となる。`flush`はbufferをflushして`Ok(())`を返す。いずれもresourceをcloseしない。
- scopeで失効したReader/Writerは4 methodともInvalidInputで拒否する。空Bytes・size 0でも失効検査を省略しない。descriptorの寿命は既存foreign-ownerのlast-dropとscope退出規則に従う。

### 6.8 移植的stream操作とpath一括write

この節は、型制約からmethodを選ぶ5つのstream操作と、pathから開く・一括で書く3つの操作を扱う。利用者が渡す公開引数と、内部で合成するcallbackを区別する。

**型制約から選ぶmethodと、共通する所有権**

`std.io.stream.read` / `read_exact` / `write` / `write_all` / `flush` は、`R: Reader` または `W: Writer` が選ぶ実装をコールバックとして渡す。`File` と利用者定義型は同じ標準トレイト契約に従う。`read` の型付きバッファ版は公開 MIR と Darwin arm64 の LLVM AOT で提供する。LLVM AOT では `reml_std_io_stream_read_v2` がバッファを確保し、書き込み借用を渡す。取得範囲を独立した `bytes` に写してからバッファを解放する。

5関数のReader/Writerはcall中だけ可変借用し、入力Bytesはcall中だけ借用する。返却Resultと成功payloadは独立したowned Reml ARCである。

**読み取り：短いreadと必要byte数の確保**

- `read(reader, max_bytes)` は最大 1048576 バイトの `Buffer<u8>` を用意し、選択した `Reader.read` を1回呼ぶ。実装は `base.builtin.buffer.len` で書き込める範囲を確認できる。受け入れる報告値は `0..=max_bytes` で、成功時は先頭から報告数分を独立した不変の `bytes` にする。空バッファでもトレイトを呼ぶ。EOF の結果は空の `bytes` になる。上限超過はコールバックを実行する前に `LimitExceeded` とし、負の報告値やバッファ長を超える報告値は `InvalidInput` とする。`stream.read` と `read_line` は、コールバックが異なるバッファ長で成功を報告した場合も `InvalidInput` を返す。読み取りの `Err` はそのまま返し、コールバックの `panic` は呼び出し元に伝播する。
- `reader.read_into(buf)` は標準 `Reader` の `read` を一度呼び、`buf: &write Buffer<u8>` を渡す表記。`buf` は `let` で束縛でき、書き込んだ件数は `Result<int, IoError>` で返る。標準の `File` と動的 `Reader`、利用者定義型、`R: Reader` のいずれも既存のトレイト実装を使う。
- `reader.read_up_to(max_bytes)` は `std.io.stream.read(reader, max_bytes)` を呼ぶ表記。`max_bytes` は `uint`、返値は `Result<bytes, IoError>`。上限、借用、効果、空の読み取り、取得した `bytes` の独立性は同じ契約に従う。
- `read_exact(reader, size)`は最大1048576 byteまでを許し、MIRとLLVM AOTで選択した`Reader.read_exact`のResultを返す。成功Bytesの長さが`size`と異なる場合はInvalidInputとする。標準Readerが必要byte数より先にEOFへ達した場合は、`UnexpectedEof` とともに `IoError.read_exact_eof` に要求数と取得済みバイト列を返す。失敗までに進んだ入力を巻き戻さない。

**書込み：部分成功と全byteの書込み完了**

| 操作 | 部分成功・進捗0・空入力の扱い |
| --- | --- |
| `write` | methodを1回呼び、部分writeを成功として実byte数を返す |
| `write_all` | 未書込みsuffixに対して反復する。非空suffixで進捗0なら `WriteZero`、空Bytesはcallbackを呼ばず成功する |

- `write(writer, bytes)`は選択した`Writer.write`を1回呼び、部分writeを成功として実byte数を返す。報告値が入力長を超える場合はInvalidInputである。
- `write_all(writer, bytes)`は未書込みsuffixに対して`Writer.write`を繰り返す。全byteを書いた時だけ`Ok(())`となり、途中の`Err`はpayloadを変更せず返す。非空suffixに`Ok(0)`が返ると進捗不能のWriteZeroとする。空Bytesはcallbackを呼ばず成功する。

空入力の扱いは操作ごとに読む。`write_all` の空Bytesでcallbackを呼ばない規則と、§6.7の4 methodで空Bytes・size 0でも失効検査を省略しない規則を区別する。

**flushと永続化の境界**

- `flush(writer)`は選択した`Writer.flush`を1回呼び、resourceをcloseしない。基盤providerはInterruptedを安全に再試行してよいが、再試行によってbyteを重複させてはならない。

`write_all` の成功と `flush` は、永続媒体への同期を保証しない。永続化は既存の `sync_data` / `sync_all` の責務であり、[§5のファイル契約](#5-ファイルストリーム契約)を参照する。この区別は[P50の確定判断](decisions/p50-io-filesystem-path-portable-std-multi-layer-gap-003-architecture-decision.md)に従う。

**pathからの生成・一括書込みと失敗の優先順位**

`std.io.stream.open_reader`は`std.io.open`、`open_writer`は`std.io.create`と同じFile owner、失敗分類、`FileOptions`正規化を使用する。`std.io.write_bytes` はファイルを開き、すべてのバイトを書き込み、フラッシュして閉じる。ファイルを取得した後は、書き込みの成否にかかわらずクローズを一度試みる。書き込みまたはフラッシュとクローズの両方が失敗した場合は、先に失敗した段階の `kind`、`operation`、`path` を保持し、`IoError.message` にクローズ失敗の分類も記録する。クローズだけが失敗した場合は、その `IoError` を返す。 D19の検証

`write_bytes` は保存先への直接書き込みを行う。原子的に保存する入口は `std.io.fs.write_atomic(destination, contents, durability)` とする。保存先の親ディレクトリを開き、同じディレクトリに非公開権限の一時ファイルを作って全量を書き、保存先を一度に置き換える。保存先が欠落している場合は新規に作る。

```reml
pub enum AtomicWriteDurability =
  | VisibilityOnly
  | Sync

pub enum AtomicWriteError =
  | BeforeReplace(IoError)
  | AfterReplace(IoError)
```

| 指定・結果 | 意味 |
| --- | --- |
| `VisibilityOnly` | 一時ファイルの書き込みと終了を確認し、版を切り替える |
| `Sync` | 一時ファイルを同期してから版を切り替え、その後で保存先の親ディレクトリを同期する |
| `BeforeReplace(cause)` | 今回の操作による置換は成立していない。対応する原子的置換が利用できない場合は、一時ファイルを作る前に `UnsupportedPlatform` を返す |
| `AfterReplace(cause)` | 今回の操作による置換は成立した。親ディレクトリの同期に失敗し、クラッシュ後に新版が残ることは確認できなかった |

初期の公開経路はmacOSとLinuxの実ファイル提供元を使う。macOSではローカルファイルシステムで置換し、APFSとHFSで `Sync` に対応する。Linuxではext系、XFS、Btrfsで置換と同期に対応し、tmpfsでは `VisibilityOnly` に対応する。CLIで実ファイルを変更するには `--capability filesystem` を指定する。 [ファイルとディレクトリの同期](https://man7.org/linux/man-pages/man2/fsync.2.html)

**ストリームの原子的な保存**

`std.io.fs.with_atomic_writer(destination, f)` は、出力先と同じディレクトリに非公開権限の一時ファイルを作り、コールバック内でだけ借用できる `Writer` を渡す。コールバックが `Ok(value)` を返し、Writer のクローズと単一の名前変更が成功したときに `Ok(value)` を返す。出力先がなければ新規に作る。置換の保証範囲は `VisibilityOnly` と同じで、クラッシュ後のデータ保持は保証範囲外とする。

コールバックが `Err` を返すか、クローズや名前変更に失敗した場合は、既存の出力先を保持し、一時ファイルの削除を試みる。コールバックが中断した場合も解放時に一時ファイルの削除を試みる。コールバックとクローズがともに失敗した場合はコールバックの `IoError` を主な失敗として扱う。出力の準備と置換の失敗ではそれぞれ `OpenWrite` と `atomic_replace` に出力先のパスを付ける。Writer の書き込み、フラッシュ、クローズの失敗には一時ファイルのパスが付く。

複数資源の `with` では `with_atomic_writer` を先頭に置くと、内側の Reader のクローズまで成功した後に出力先を置換できる。一時ファイルの作成と置換は実ファイル提供元で行う。CLI での実行には `--capability filesystem` が必要で、macOS と Linux の MIR、Darwin arm64 の LLVM AOT で利用できる。 [ファイル連結の実行例](../../../docs/examples/file_io/join_files_atomically/main.reml)

**提供targetと検証範囲**

この節の8関数はDarwin native LLVM AOTをcurrent supported targetとする。WASIおよびinterpreterに同等のtrait dispatch・filesystem providerがない間は、コンパイル時のstable unsupportedとして副作用前に停止し、native symbolをwasm artifactへ残さない。

methodとstream関数の公開型・guard、Bytesのaliasとcallbackの失敗・owner、targetごとの提供・検証範囲は実行台帳のF357で照合する。native helperや過去のAOT結果だけで、全providerの意味・所有権・target同等性を宣言しない。

## 7. リソース解放・監査・非同期統合

本節は、解放責任を表す型・関数の宣言、監査の入口、別章へ委ねる統合の境界をまとめる。次のコードは宣言片であり、単独で実行する用例ではない。

```reml
type ScopeGuard<T> = new {
  value: T,
  on_drop: fn(T),
}

fn guard<T>(value: T, on_drop: fn(T)) -> ScopeGuard<T>
fn into_inner<T>(guard: ScopeGuard<T>) -> T

```

**解放責任とproviderごとの実現方法**

- `with_reader` / `with_writer` は `defer` と同値の解放保証を提供する。

`defer` の予約・脱出経路・LIFOの正本は[D.3](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)を参照する。nativeの失効・closeと公開MIRのhandle失効は[§6.5](#65-scoped-readerwriterの現行物理abi)を読み合わせる。この節の`ScopeGuard`宣言と、RustのDrop、nativeの明示的な失効・close、MIRのregistryという具体的な実現方法を区別する。既存のscoped resource契約はP05の判断に従う。

`ScopeGuard` / `guard` / `into_inner` の公開登録、所有権、`defer`と各providerの対応は実行台帳のF358で照合する。特定のproviderが持つ後始末の経路を、言語の`defer`の全保証を検証した証拠へ拡張しない。

**資源追跡のfacade名と内部機能**

- `track_resources`, `list_open_resources`, `force_cleanup_resources` は将来の facade 名として維持し、現行 runtime では leak tracker API 群が同等責務を担う。

ここでの「同等責務」は内部の追跡機能への案内であり、上記3名の公開署名や、資源の列挙・強制cleanupを提供済みとする一覧ではない。追跡情報のsnapshot/resetと、実資源の列挙・解放は区別する。

**非同期統合と監査envelopeの正本**

- 非同期 I/O ブリッジ (`async_read`, `async_write`, `batch_process_files`, `stream_file_contents`, `IoPool`) は [`std.concurrency`](../concurrency/reference.md) を通じて `std.concurrency.*` を正本とし、本章では同期 API からの境界だけを定義する。

### 7.1 `std.io` の外側へ送るもの

同期I/Oを他の機能へ接続するときは、次の責務の正本を参照する。本章の境界の説明から、委譲先の公開型・実装・全targetの提供完了を推定しない。

| 責務と正本 | 章への入口 |
| --- | --- |
| scheduler、pool、queue、backpressure の正本は `std.concurrency.*`。 | [`std.concurrency`](../concurrency/reference.md) |
| diagnostics transport や sink の正本は診断の出力。 | [`std.system`](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| audit event 名、metadata naming、相関値の正本は監査の記録。 | [`std.system`](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| platform 固有の file handle や watcher backend は `std.platform.*` または internal 実装側を参照する。 | [`std.platform`](../platform/reference.md) |

<a name="10-公開mir-scoped-copy-slice"></a>

### 公開 MIR のスコープ付きファイル I/O

**対象操作と利用条件**

公開MIRエンジンは、同期の `with_reader`、`with_writer`、`copy`、標準の `Reader.read`、`Reader.read_exact`、`Writer.write`、`Writer.flush` を実行する。直接呼び出しで実ファイルを使う場合は `filesystem` capability を要求する。提供元を差し替える場合は、[テストのファイル I/O フィクスチャ](#34-テストのファイルioフィクスチャ)または[標準 `Io` ハンドラー](#33-既存-api-との対応)の条件に従う。

ファイルを開いてからコールバックを呼び出し、コールバックの間は同じハンドルとファイル位置を使う。`with_writer` はファイルを新規作成するか、既存の内容を切り詰めてからコールバックを実行する。開けなかった場合は `Err` を返す。`Reader.read_exact` は指定したバイト数を現在位置から読み、`bytes` を返す。0 バイトは位置を変えずに成功し、途中で EOF に達した場合は取得済みのバイトを消費して `UnexpectedEof` を返す。負数は `InvalidInput` を返し、位置を変えない。`copy` は読み取りと書き込みの現在位置から続ける。

公開名・型・効果の契約は[名前空間と公開入口](#41-正準namespaceと互換入口)を読み合わせる。ここでのMIR handleと、nativeのforeign owner・descriptorは[§6.5の比較](#65-scoped-readerwriterの現行物理abi)で区別する。

**scope退出と後続の利用**

コールバックの正常終了、`Err`、`panic`、協調的な取消し、実行診断のいずれでも、コールバックの後始末の後でハンドルを失効させ、実ファイルのクローズを一度試みる。失効したハンドルによる後続の `copy` は `execution.mir.resource_invalid` で拒否する。`read_exact` と `flush` は `InvalidInput` を返す。

クローズが成功した場合はコールバックの結果をそのまま返す。クローズだけが失敗した場合は `Err(IoError)` を返す。コールバックも `Err` を返していた場合は元の分類と文脈を保ち、クローズ失敗の分類を `IoError.message` に加える。`panic` や取消しなどの実行診断がある場合は元の理由を主診断に保ち、クローズ失敗を `details.cleanup_failures` の末尾に記録する。 [後始末の失敗を保持する規則](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)

ハンドルの確保が実行予算を超えた場合は、登録せずに予算診断を返す。コールバック内で取消しを検出した場合は、登録済みの `defer` が実行される間はスコープ内のハンドルを利用できる。コールバックから退出するとハンドルは失効する。 取消しと実ファイルの検証

値がscope外に残る場合も、handleが有効な期間を延長するものではない。各出口・registryの所有権・実行予算や取消しとの対応は実行台帳のF355で照合し、過去に確認した正常・失敗ケースを、全出口の実証へ広げない。

**教材の出力先と、このsliceの範囲**

`reml test`のfile-copy教材は`--env REML_BOOK_V09_OUTPUT=<一時file>`で出力先を注入し、repository内固定出力を使わない。

教材の入口は[file_copy_surface.reml](../../../docs/books/programming/examples/V09/check/file_copy_surface.reml)と[実践CLIのV09](../../../docs/books/programming/volumes/V09-files-practical-cli.md)を参照する。入力fixture・出力先・能力をそろえた実行結果と、教材の公開名や型の検査結果は分けて確認する。教材と現在の公開契約の同期は、上記F360で追跡する。

この公開MIR sliceはwatcher、seek、metadata、symlink安全性、非同期I/Oまで保証しない。

## 8. ガイドと実例

本章の契約を利用する流れは、次の順で読む。実践手順の正本はガイド、APIの型・所有権・失敗条件の正本は本章と関連仕様である。

| 目的と入口 | 読み取る内容 |
| --- | --- |
| [Remlプログラミング V09](../../../docs/books/programming/volumes/V09-files-practical-cli.md) | 第9章でパスの制約、設定の読み取りと検証、失敗の扱いを辿る |
| scoped copyの代表例：[file_copy/canonical.reml](../../../tests/examples/practical/std_io/file_copy/canonical.reml) | `with_reader` / `with_writer` / `copy` と `sandbox_path` の接続。資源を使うscope、pathの型とsandbox判定の扱いを確認する |

**実行前に確認すること**

両代表例の `main` はgate用fixtureへの固定パスを含む。利用するengine / targetと入力・出力先を確認し、fixtureの準備と、構文・型の検査、実行結果の確認を分ける。設定例の `main` は外側の `Result.is_ok` だけを見るため、終了値0だけを設定decodeの成功の証拠にしない。copy例は `sandbox_path` のResultを破棄しており、この例だけでsandbox違反時の停止を実証したとはしない。

> **実装との照合（2026-11-02）。** 当時のcopy例は `Path` / `PathBuf` の型不一致と旧名 `std.io.copy` の名前解決で拒否された。設定例は型検査を通過した。現行のcopy例には[§4.1の正準名](#41-正準namespaceと互換入口)と `Path` 型の書込み先を使う。fixture・結果・scope・sandbox・targetの確認は実行台帳のF359で追跡する。

## 10. `std.io.print`: ヘルプとエラー整形

本節は、文字列の出力契約と、CLIのヘルプ・エラーを並べる規則を扱う。以下は公開関数と組み込みの署名である。

```reml
pub fn std.io.print(text: string) -> Result<(), IoError> !{io}
pub fn std.io.println(text: string) -> Result<(), IoError> !{io}
pub fn std.io.eprintln(text: string) -> Result<(), IoError> !{io}
pub fn std.io.eprintln_error(error: IoError) -> Result<(), IoError> !{io}
pub fn std.io.stdout() -> Writer !{io}
pub fn std.io.stderr() -> Writer !{io}
fn printf(template: string, args: ...) -> Result<(), IoError> !{io}
```

**出力先と末尾の改行**

`println`は入力bytesの直後へLF 1 byteを追加し、入力末尾の改行を検査・除去しない。`eprintln`は`println`と同じ文字列表現と末尾改行規則を使い、出力先だけをstderrへ変える。

| 操作 | 出力先 | 末尾に追加するbytes |
| --- | --- | --- |
| [`print`](#54-bounded-whole-input-と表示) | stdout | なし |
| `printf` | stdout | なし |
| `println` | stdout | LF 1 byte |
| `eprintln` | stderr | LF 1 byte |
| `eprintln_error` | stderr | LF 1 byte |

**入力の所有権・戻り値・提供環境**

入力Strはborrowし、呼出し後もcallerが所有する。

`eprintln_error(error)` は `IoError` を借用し、`eprintln(format_error(error))` と同じ一行を標準エラーへ出力する。公開 MIR とネイティブ LLVM AOT で提供する。

`print`、`println`、`printf`、`eprintln`、`eprintln_error` の戻り値は `()` である。呼び出し側で失敗を受け取らない。

- **標準出力へ書けなかった場合:** 処理は続く。`main` が成功で終わっても、プロセスの終了コードは1になる。最初の失敗で標準エラーに1行を出力する。読み手が閉じた場合（`| head` など）は、この1行を出さない。
- **標準エラーへ書けなかった場合:** 知らせる先がないため、無視する。

出力し続けるプログラムは、読み手が閉じても止まらない。その場で失敗を扱う場合や、失敗したら処理を打ち切る場合は、`stdout()` と `std.io.stream.write_all` を使う。WASI では `stdout()` を使えないため、失敗は終了コードだけで分かる。

Prelude の `print` と `println` はそれぞれ `std.io.print` と `std.io.println` を参照する。

組み込みの `printf` は、`printf("値={}\n", value)` のように直接呼び出す。第1引数を文字列リテラルとし、残りの引数をソース順に一度ずつ評価して `format` と同じ規則で整形する。整形結果には `std.io.print` の出力・エラー契約が適用される。同じ名前の関数や束縛がスコープにあれば、その名前解決を優先する。 [書式指定](../text/reference.md#62-文字列補間と-format)

`stdout()` と `stderr()` はそれぞれの出力先を `Writer` として返す。入力バイト列をすべて渡すには `std.io.stream.write_all` を使い、送り出しの成否は `std.io.stream.flush` の結果で確認する。得た値を破棄してもプロセスの標準出力・標準エラーは閉じない。

公開MIRとDarwin arm64 LLVM AOTで、標準出力・標準エラーの `Writer` を利用できる。WASIの提供範囲は `print`、`println`、`eprintln`。公開MIRは実行結果に出力を取り込み、`reml run` が実行結果を呼び出し元のストリームへ転送する。単体のネイティブAOT実行ファイルは、実際の出力先の失敗を呼び出し側の `IoError` に返す。

書式付きの `printf` は、`format` を実行できる公開 MIR とネイティブ LLVM AOT・LLVM JIT で利用できる。

**CLIの整形と、flags・diagnosticsの責務**

- `CliCommand<T>` から `std.system.cli.render_help` で使用法を生成し、未知フラグや引数不足では `CliError.hint` に提案文を入れる。
- CLI 出力は diagnostics の CLI フォーマット規約に従い、`CliError` 由来診断は `cli.parse.failed` を既定とする。
- `reml run` と `reml build` が標準エラーへ実行診断を書き込めなかった場合も、元の実行結果と終了値を保持する。`--outcome` には元の診断を記録する。
- `CliCommand<T>` と `CliError` の意味論は [`std.system`](../system/reference.md) の `std.system.cli` 節を参照し、本節では表示順とテキスト整形を正本として扱う。

型と解析結果は[std.system §33](../system/reference.md#33-型付きcliと環境照会)、CLI診断のenvelope・transportは[std.system §34](../../../runtime/reference/diagnostics-audit-capabilities.md#34-stdsystemdiagnostics-cli-診断と監査)を読み合わせる。文字列を出力する関数と、解析失敗を診断へ写して整形する処理を分けて確認する。

出力の型・効果・ownerとengine / target、ヘルプ生成・hint・診断への写像の実装対応は実行台帳のF361で追跡する。個別の出力結果や過去の検証記録だけで、CLI整形全体や全環境の対応完了を判断しない。

### 10.1 ヘルプ整形規則

ヘルプを生成するときは、表示する項目の順序と、項目内での列挙順を区別する。

| 対象 | 整形規則 |
| --- | --- |
| 項目の表示順 | 出力順は `Usage` -> `Summary` -> `Commands` -> `Arguments` -> `Flags` -> `Examples` とする。 |
| コマンド名 | `Usage` 行は `name` を優先し、未指定時は `cli` を使う。 |
| 宣言の列挙順 | `Commands`, `Arguments`, `Flags` は宣言順で列挙する。 |
| 再利用する実行例 | `Examples` は `argv` をそのまま再利用できる形で 1 行ずつ表示する。 |

### 10.2 エラー整形規則

解析失敗の表示は、次の位置・条件に従って組み立てる。

| 位置・条件 | 表示する文字列 |
| --- | --- |
| 先頭 | 先頭行は `error: <CliError.message>` とする。 |
| `CliError.hint` がある場合 | `CliError.hint` がある場合は `hint: <hint>` を出力する。 |
| 末尾 | 末尾には `help: --help を参照` の固定導線を置く。 |

上記文字列は diagnostics 側の CLI 表示に統合され、`cli.parse.failed` の `Diagnostic.message` / `notes` に反映する。

<a name="9-互換注記"></a>

## 互換と移行

本節は、旧章からの移行、計画APIの実装段階、関連する正本への読み替えをまとめる。個別関数の廃止済みの名前と移行先は[§4.1](#41-正準namespaceと互換入口)、互換aliasの共通方針は[標準ライブラリの選定・階層化 §9](../stdlib-selection-and-layering.md#9-互換性原則)を参照する。

**旧章と、計画APIの実装段階**

- 旧 `2-7-core-io-path.md` の IO 部分を本章へ移す。
- 効果ハンドラ正準 API は本章で契約を固定し、runtime での façade 導入は後続フェーズで進める。

旧章名は章構成の移行を示す。上記の効果ハンドラは[§3.1〜§3.3の計画API](#31-効果ハンドラ正準-api計画-api)として読み、通常のdirect-call入口の提供状況は個別の契約で確認する。

**diagnostics・audit・asyncの参照先**

旧来の導線は、責務に応じて次の正本へ読み替える。診断の内容モデルと、その表示・配送を分けて読む。

| 責務 | 読み替える正本 |
| --- | --- |
| 診断の基本モデル・公開構造 | [std.errorsの`std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) |
| 診断の提示・収集・report / transport | [診断の出力](../system/reference.md#1-位置付け) |
| 監査イベント・相関値・metadata | [監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md#6-stdsystemaudit-auditenvelope) |
| 非同期I/Oのtransport・pool等 | [std.concurrencyの`std.concurrency.*`](../concurrency/reference.md) |

**旧resource記述の扱い**

- 旧 resource 系の制限表現は本章の一部としては扱わず、別章または ecosystem / runtime guide で受ける。

本章の資源解放は[§7](#7-リソース解放監査非同期統合)、nativeとMIRのscoped resourceの違いは[§6.5](#65-scoped-readerwriterの現行物理abi)を参照する。旧記述と移行先の対応、公開名・計画API・教材の同期は実行台帳のF360で追跡する。
