# `std.net`

> 正準名: `std.net`
>
> 目的: `std.net` として、URL・HTTP・socket・naming の基本契約を定義する。

本章は、URLの解析、名前とアドレスの解決、HTTP、TCP / UDPの基本契約をまとめる。操作の公開入口・失敗・所有権を確認し、診断、監査、capability、非同期運用を担当する他章と読み合わせる。

最初に[§1の責務分担](#1-位置付け)と[§2の読み方](#2-本章の読み方)を読み、[§3の範囲](#3-初期-api-範囲)・[§4の効果とcapability](#4-効果タグと-capability)から個別の契約へ進む。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト |
| 効果タグ | `effect {net}`, `effect {io}`, `effect {io.async}` |
| 正準名 | `std.net` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.concurrency`, `std.io`, `std.text` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.io`](../io/reference.md), [`std.errors`](../errors/reference.md), [`std.os`](../os/reference.md), [`std.concurrency`](../concurrency/reference.md) |

「ドラフト」は文書の成熟度を示す。個別APIの公開契約・実装状況・engine / targetごとの検証範囲は、それぞれの本文と対応記録で確認する。章の分類だけから、すべての操作が未実装または全面対応済みとは判断しない。

効果タグは本章で扱う操作の分類であり、すべての呼出しに3タグを一律に要求する一覧ではない。URL解析などの純粋操作と、DNS・接続・送受信を行う操作の違いは[§4](#4-効果タグと-capability)を参照する。必要な効果、capabilityの要求と実際のgrant、実行環境での提供は分けて確認する。

契約参照モジュールは規則を読み合わせる先であり、利用者のimportや実装のlink依存の一覧とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章が定めるネットワークの基本契約と、他章・製品仕様へ委ねる責務を分けて読む。

- 本章は `std.net` の正本章である。
- `std.net` は URL、HTTP、socket、naming の入口であり、移植的ネットワーク API の正本を担う。
- 安全性優先で、失敗は `Result` と明示的な error 型で返す。
- diagnostics の基本モデルは `std.errors.diagnostic`、report / transport は診断の出力、監査相関は監査の記録を参照する。
- capability gate や実行環境への接続は能力の検査を参照し、async transport や timeout / retry 運用は `std.concurrency.*` を参照する。
- socket や handle が platform と接続しても、移植的ネットワーク API の意味論自体は本章に残す。
- HTTP の待ち受けは [`std.net.http.server`](http-server.md) にまとめる。TLS の厚い抽象は後続段階で拡張する。

| 確認したいこと | 担当する正本 | 読み合わせる範囲 |
| --- | --- | --- |
| URL、名前・アドレス、HTTP、TCP / UDPの基本契約 | 本章の[アドレス・名前解決・URL](#5-アドレス名前解決url)以降 | 公開入口、型・失敗・所有権、個別の利用条件 |
| 診断の基本モデル | [`std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) | 失敗を共通診断へ写すモデル |
| 診断の提示・report / transportと監査相関 | [診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md) | 診断の出力と監査の記録の責務 |
| capability gateと実行環境への接続 | [std.system §22](../../../runtime/reference/diagnostics-audit-capabilities.md#22-stdsystemruntime-stage-と-capability-検証) | 要求・grant・Stageと検証主体 |
| async transport、timeout / retry、scheduler / pool運用 | [`std.concurrency`](../concurrency/reference.md) | ネットワーク操作と非同期運用の境界 |
| OS固有のsocket・handleと内部provider | [`std.os`](../os/reference.md) | 移植的な意味論とOS固有契約の接続 |

**基本章と製品仕様の境界。** HTTPは[§6](#6-stdnethttp)にまとめる。上の拡張方針、個別に確定したpackageの契約、targetごとの実証範囲を区別し、名前の対応だけで提供済みとは判断しない。

文書の成熟度、基本APIと製品境界、型・効果・capability・ownerとengine / targetの実装対応は実行台帳のF362で追跡する。内部Rust moduleやcatalogの登録、過去の限定的な検証記録は、それぞれが示す範囲で確認する。

## 2. 本章の読み方

まず、基本契約を探す入口と、別の正本へ委ねる運用・実装の境界を確認する。

- `std.net` の契約は本章にまとめる。
- URL、HTTP、TCP / UDP、socket、監査キーの最小語彙を本章から案内する。
- transport・scheduler・pool 運用は `std.concurrency.*` の正本を参照し、本章ではネットワーク契約との境界だけを定義する。
- raw socket や OS 固有オプションは `std.sys.*` や internal 実装側へ送る。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 初期範囲とAPI系列の読み分け | [§3](#3-初期-api-範囲)・[§3.1](#31-sibling-章への読み分け) |
| 効果と通信に必要なcapability | [§4](#4-効果タグと-capability) |
| URL、アドレス、名前解決 | [URL の解析と構築](#url-の解析と構築)・[アドレスと名前解決](#アドレスと名前解決) |
| HTTPの基本型とclient | [§6](#6-stdnethttp) |
| HTTP サーバー | [`std.net.http.server`](http-server.md) |
| TCP / UDPの資源と操作 | [§7](#7-stdnettcp)・[§8](#8-stdnetudp) |
| 共通の失敗・監査・診断キー | [§9](#9-neterror)・[§10](#10-監査ログと診断キー) |

## 3. 初期 API 範囲

以下の初期範囲、主要契約の所在、下位領域の見取り図を分けて読む。系列名だけでimport先や実装の提供範囲を決めず、個別の公開名・型・利用条件を確認する。

初期フェーズで扱うのは次である。

- `std.net.url`
- `std.net.http`、`std.net.http.server`
- `std.net.tcp`
- `std.net.udp`
- `std.net.naming`

主要シグネチャと error 契約は本章へ移管済みである。
大きい使用例と運用手順は、必要に応じて `docs/guides/` と `examples/` へ分配する。

実践手順の入口は[std-net-basics.md](../../../docs/guides/runtime/std-net-basics.md)と[実用サンプルのREADME](../../../tests/examples/practical/std_net/README.md)を参照する。サンプルが前提にするendpoint・fixture・能力・targetを確認し、検査結果と実際の通信結果を分けて読む。

**下位領域の見取り図。** 次の名前は責務を探すための分類であり、独立した仕様ファイルや、全APIが提供済みであることを示す一覧ではない。

- 下位章の見取り図: `std.net.addr`, `std.net.tcp`, `std.net.udp`, `std.net.url`, `std.net.http`, `std.net.websocket`, `std.net.mime`, `std.net.naming`

見取り図の分類と、実際の公開パス・正本・提供範囲の対応は実行台帳のF363で照合する。記載した系列名だけから、互換aliasや新しい公開入口を補わない。

### 3.1 sibling 章への読み分け

次の規則で、基本契約、名前解決、製品仕様、内部transportの担当を確認する。

- URL の構文・正規化・authority は `std.net.url` を前提に読む。
- request / response / header / status / client 基本契約は `std.net.http` を前提に読む。
- TCP / UDP と、そのオプションは `std.net.tcp` と `std.net.udp` を前提に読む。
- DNS や名前解決ポリシーは `std.net.naming` 側へ送る。
- transport 実体や raw socket は `std.sys.*` または internal 実装側へ送る。

| 系列・関心 | 本文・正本への入口 | 読み分けること |
| --- | --- | --- |
| URL | [URL の解析と構築](#url-の解析と構築) | 構文・正規化・authorityと、通信に依存する操作の条件 |
| アドレスと名前解決 | [アドレスと名前解決](#アドレスと名前解決) | 純粋な解析・整形と、DNS / resolverを利用する操作 |
| HTTP | [§6](#6-stdnethttp) | 要求の組み立て、送信、上限と取消し、失敗 |
| TCP / UDP | [§7](#7-stdnettcp)・[§8](#8-stdnetudp) | 接続、送受信、終了の契約 |

上表は見取り図を読むための導線である。`std.net.*`の名前とpackage / profileの名前の対応を、同じAPI IDや同じ署名を持つaliasとみなさない。元の契約を保つ条件と移行の境界は、対応する個別節で確認する。

## 4. 効果タグと capability

本節では、操作が持つ効果、利用に必要なcapability、検証と監査の担当を分けて読む。効果を宣言することと、実行に必要な権限を付与されることは別の条件である（[効果と安全性](../../../spec/control/effects.md)）。

`effect {net}` は DNS 解決、接続、送受信、ネットワーク構成に依存する URL 検証を含む。

`std.net` の API は原則として `effect {net}` を要求し、必要に応じて `effect {io}` / `effect {io.async}` を併記する。

- `effect {net}` を伴う操作は監査の記録の metadata に `net.*` キーを残す。
- `std.net.url.parse` / `build` は `@pure` とし、URL 解析だけでは `effect {net}` を要求しない。
- 初期 capability は `net.http.client`, `net.tcp.connect`, `net.tcp.listen`, `net.udp.bind`, `net.udp.send`, `net.udp.receive` を対象とする。起動時に `--capability net --capability net.tcp.connect` のように渡す。ビルドしたプログラムを直接起動するときは、環境変数で `REML_LAUNCH_CAPABILITIES=net@stable,net.tcp.connect@stable` のように渡す。
  - `Tcp.connect` は `net.tcp.connect`、`Tcp.bind` と HTTP サーバーの `listen`、`serve_at` は `net.tcp.listen`、`Udp.bind`、`Udp.send_to`、`Udp.receive_from` は `net.udp.bind`、`net.udp.send`、`net.udp.receive` を確かめる。許可がないと `NetErrorKind.PermissionDenied` になり、診断キーは `execution.capability.denied` になる。
  - すでに開いているストリームの読み書き、`accept`、`local_address`、`shutdown`、`close` は新しく許可を求めない。
- capability gate の詳細は能力の検査を参照し、本章はネットワーク側の最小 capability 語彙を定義する。

| 確認する条件 | 読み分けること | 詳細への入口 |
| --- | --- | --- |
| `effect {net}` | DNS・接続・送受信などの作用と、純粋な解析・整形を区別する | [URL の解析と構築](#url-の解析と構築)・[アドレスと名前解決](#アドレスと名前解決)と各操作の契約 |
| `effect {io}` / `effect {io.async}` | 必要な追加効果を操作ごとに確認する。本章の3タグを全呼出しへ一律に課さない | 個別APIの署名・利用条件、[効果と Capability](../../../spec/control/effects.md) |
| `@pure` | 上記の`parse` / `build`はURL解析だけでは`net`を要求しない。他の操作も個別の純粋性の規定を読む | [URL の解析と構築](#url-の解析と構築)と[アドレスと名前解決](#アドレスと名前解決) |
| capability | 初期6語彙、各操作の要求、実際のgrantとStageを分けて確認する | [std.system §22](../../../runtime/reference/diagnostics-audit-capabilities.md#22-stdsystemruntime-stage-と-capability-検証)と各操作の契約 |
| 監査 | `net`を伴う操作の監査metadataと、通信そのものの結果を区別する | [§10の監査ログと診断キー](#10-監査ログと診断キー)、[監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| 実行環境 | 効果・権限の条件に加え、利用するAPI・provider・engine / targetの提供範囲を確認する | 個別APIの契約と[std.system §22](../../../runtime/reference/diagnostics-audit-capabilities.md#22-stdsystemruntime-stage-と-capability-検証) |

例えば、`Url.parse`による解析と、そのURLを使う接続は別の操作である。解析が`@pure`であることから、接続側の効果やcapabilityを省略できるとは判断しない。

公開APIごとの効果・capability対応、検証順序、監査情報と実装・targetの対応は実行台帳のF364で照合する。catalogやregistryへの登録、型検査の通過を、実行許可や全target対応の証拠とみなさない。

## 5. アドレス・名前解決・URL

接続先を扱う場合は、アドレスの表現と名前解決を確認する。URL を持つ場合は解析と構築の操作から始め、HTTP やソケットの接続契約へ進む。

<a name="51-stdnetaddr-と-stdnetnaming"></a>

### アドレスと名前解決

数値IPアドレスの解析・整形には `std.net.addr` を使う。名前とアドレスの解決には `std.net.naming` を使う。 [ネットワークの効果と権限](#4-効果タグと-capability)

| 公開操作 | 入力・結果の読み方 | 効果 |
| --- | --- | --- |
| `std.net.addr.format_socket` | `SocketAddress`を文字列へ整形する | `@pure` |
| `std.net.addr.parse_ip` | 文字列から`IpAddress`を解析し、失敗は`AddressError`で返す | `@pure` |
| `std.net.addr.parse_socket` | 文字列から`SocketAddress`を解析し、失敗は`AddressError`で返す | `@pure` |
| `std.net.naming.resolve` | host・service・optionsからアドレスのリストを得て、失敗は`ResolveError`で返す | `effect {net}` |
| `std.net.naming.resolve_async` | 正引きの結果を待ち、利用者の取消しや期限切れで待機を終える | `effect {net, io.async}` |
| `std.net.naming.error_kind` | `ResolveError` を借用し、呼出し側が所有する失敗種別の文字列を返す | `@pure` |
| `std.net.naming.reverse` | 数値アドレスから名前を得て、失敗は`ResolveError`で返す | `effect {net}` |

以下は公開型と署名の宣言である。型、入力条件、所有権、実行環境の条件を読み合わせる。

```reml
type IpAddress

type SocketAddress = {
  address: IpAddress,
  port: uint,
}

type AddressError

type ResolveOptions = {
  ipv4: bool,
  ipv6: bool,
  max_results: uint,
  deadline: Option<Deadline>,
  cancellation: Cancellation,
}

type ResolveError

fn format_socket(address: SocketAddress) -> string // `@pure`
fn parse_ip(text: string) -> Result<IpAddress, AddressError> // `@pure`
fn parse_socket(text: string) -> Result<SocketAddress, AddressError> // `@pure`
fn resolve(host: string, service: Option<string>, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> // `effect {net}`
fn resolve_async(host: string, service: Option<string>, options: ResolveOptions) -> Result<List<SocketAddress>, ResolveError> !{net, io.async}
fn error_kind(error: ResolveError) -> string // `@pure`
fn reverse(address: IpAddress, deadline: Option<Deadline>) -> Result<string, ResolveError> // `effect {net}`
```

**数値アドレスと型。** `SocketAddress`と`ResolveOptions`は、利用者が公開record literalで構築できる読み取り専用の値であり、フィールド再代入を認めない。DNS名は保持できない。

- `IpAddress`はDNS名を含まない正準IPv4/IPv6値である。IPv4は先頭0を持たないdotted decimal、IPv6はRFC 5952の小文字・最長zero-run圧縮へ正規化する。IPv6 zone identifierはportable面では受理しない。
- `SocketAddress`は`IpAddress`と`0..=65535`のportを所有する。IPv6の文字列表現は必ず`[address]:port`、IPv4は`address:port`とする。`std.net.tcp`と`std.net.udp`もこの型を使う。
- address入力は64 KiB以下とする。空白、DNS名、符号付きport、範囲外port、非正準でなくても解析不能なIPv4/IPv6はowned `AddressError`を返す。`AddressError`はruntime所有のopaque typed diagnosticである。

**照合中の入力条件。** 上記の「非正準でなくても解析不能」が指す範囲と、正規化前の綴りを受理する条件は、末尾のF366で照合する。正準表現の規則と入力の受理条件を同一視しない。

**正引きの入力と結果。**

- `ResolveOptions`はABI上の明示引数であり、`ipv4`と`ipv6`の少なくとも一方をtrue、`max_results`を`1..=256`とする。source-level default sugarはABIに含めない。
- `naming.resolve`はhostをIDNA正規化後253 byte以下、serviceを32 byte以下に制限する。OS resolver順を保持したまま同一`SocketAddress`を重複除去し、`max_results`で打ち切る。空結果、無効service、期限切れ、取消、resolver失敗はowned `ResolveError`とする。

| 対象 | 上限・範囲 | 読み合わせる条件 |
| --- | --- | --- |
| addressの入力文字列 | 64 KiB以下 | 数値IPの構文と、上記の入力受理条件 |
| `SocketAddress.port` | `0..=65535` | [URL のポート指定](#url-の解析と構築)とは対象を区別する |
| `resolve`のhost | IDNA正規化後253 byte以下 | 正規化の段階と長さを測る対象 |
| `resolve`のservice | 32 byte以下 | 無効serviceは`ResolveError`で返す |
| `ResolveOptions.max_results` | `1..=256` | OS順を保って重複除去し、この件数で打ち切る |

**取消しと期限。** 両方の正引きはOSへの引き渡し前に期限と取消しを確認する。`resolve` はOSの処理が進行中なら完了まで待つ場合がある。成功・失敗に関わらず、結果の公開前に期限と取消しを再確認する。`resolve_async` はOS処理が進行中でも呼出し元の待機を終えられる。待機終了後に届いた結果は破棄する。

両方の正引きが同じ実行枠を共有する。ネイティブランタイムでは、同時に実行する名前解決はプロセスあたり4件、待ち行列は32件までとする。開始前に待機が終わった要求は待ち行列から取り除く。実行中のOS呼出しが残ったときは、呼出しが戻るまでその実行枠と入力を保持する。

`error_kind` は、利用者の取消しを `"cancelled"`、期限切れを `"deadline_expired"`、OSの名前解決の失敗を `"lookup_failed"`、結果が空の場合を `"not_found"`、待ち行列の上限到達を `"queue_full"` で返す。ワーカーを利用できない場合は `"unavailable"` を返す。`ResolveError` は操作が生成するopaque値で、レコードとしてのフィールド参照を許さない。 [N87の採用仕様](decisions/rationale.md#n87-os名前解決の取消しと実処理の終了)

**逆引き。**

- `naming.reverse`は数値addressだけをborrowし、PTR名をowned `string`で返す。末尾dotは除去し、IDNA ASCII形、253 byte以下へ正規化する。実DNS結果は環境依存であり、順序や特定名をconformance保証しない。

**所有権。**

- `IpAddress`、`AddressError`、`ResolveError`は共有所有のopaque carrier、`SocketAddress`、`ResolveOptions`、`List`、`Result`はnested payloadを再帰所有する。全入力はcall中borrow、全返却値はownedである。

**実証範囲と未監査環境。** 一般の契約と、対象環境で証拠を採る範囲を区別する。

- Darwin arm64では純粋3 APIと`localhost`限定resolver conformanceを証拠化する。Wasm/WASIでは純粋APIのcore codegenとresolverのfail-closed境界を分け、JIT、interpreter、Linux、Windowsは個別証拠なしに昇格しない。

入力の受理範囲、IDNA/PTR名、resolverの検査順・失敗/owner、capabilityとengine / targetの実装対応は実行台帳のF366で照合する。限定的なlocalhostの証拠を、一般のDNS相互運用や全環境の保証へ広げない。

<a name="5-stdneturl"></a>

### URL の解析と構築

URLの文字列表現と構成要素を扱う。解析・構築・表示・相対参照の解決は、それぞれ次の操作として読む。純粋なURL操作と通信の条件は[§4](#4-効果タグと-capability)を参照する。

| 操作 | 入力と用途 | 結果の読み方 |
| --- | --- | --- |
| `Url.parse` | 文字列を解析する | 成功した`Url`または`UrlError` |
| `Url.build` | `UrlParts`の構成要素からURLを作る | 成功した`Url`または`UrlError` |
| `Url.to_text` | `Url`を正規化済みの文字列へ変換する | 入力とは独立した`string` |
| `Url.resolve` | 基準URLに対して参照文字列を解決する | 入力とは独立した`Url`または`UrlError` |

以下は公開型と署名の宣言である。構造表記によるフィールドの説明と、値を生成・所有する条件を読み合わせる。

```reml
type Url = {
  scheme: string,
  authority: UrlAuthority,
  path: string,
  query: Option<string>,
  fragment: Option<string>,
}

type UrlAuthority = {
  user_info: Option<string>,
  host: string,
  port: Option<int>,
}

type UrlParts = {
  scheme: string,
  user_info: Option<string>,
  host: string,
  port: Option<int>,
  path: string,
  query: Option<string>,
  fragment: Option<string>,
}

fn Url.parse(text: string) -> Result<Url, UrlError>      // `@pure`
fn Url.build(parts: UrlParts) -> Result<Url, UrlError> // `@pure`
fn Url.to_text(url: Url) -> string                        // `@pure`
fn Url.resolve(base: Url, reference: string) -> Result<Url, UrlError> // `@pure`
```

**型と値の生成。** 公開フィールドを読むことと、同じ形のrecord literalから値を作ることは別の契約である。次の型はいずれも読み取り専用であり、フィールド再代入を認めない。

| 型 | 値の取得・構築 | 構造表記の読み方 |
| --- | --- | --- |
| `Url` | URL操作が生成する。raw record literalからの構築は認めない | `scheme`、`authority`、`path`、`query`、`fragment`を読む公開契約 |
| `UrlAuthority` | `Url`の`authority`から取得する。raw record literalからの構築は認めない | `user_info`、`host`、`port`を読む公開契約 |
| `UrlParts` | 利用者が7フィールドのrecord literalを構築し、`Url.build`へ渡す | 構築用の入力値であり、生成済み`Url`とは区別する |
| `UrlError` | URL操作の失敗結果から取得する。raw record literalからの構築は認めない | 下記の`kind`、`message`、`diagnostic_key`を読む公開契約 |

公開フィールドの読み取りは、runtime内部のURL registryや生handleを公開するものではない。不透明なcarrierによる保持と、公開するフィールドの型・意味を分けて読む。

**正規化と入力条件。**

- `scheme` は ASCII 小文字へ正規化する。
- `host` は IPv4 / IPv6 / DNS 名を取り、IDN は punycode へ正規化する。`parse` と `build` は同じ検査を使い、正規化した `authority.host` を `to_text` へ渡す。不正なホスト名は `InvalidHost` と `net.url.invalid_host` を返す。
- IPv6 の URL には角括弧を使う。`UrlParts.host` には角括弧の有無にかかわらず IPv6 を指定でき、正規化した URL は圧縮したアドレスを角括弧で囲む。
- `path` は空なら `"/"` に正規化する。明示ポートの範囲は `1..=65535` で、`0` を `InvalidPort` と `net.url.invalid_port` で拒否する。
- `http` と `ws` の既定ポートは `80`、`https` と `wss` は `443`。明示した既定ポートも整形時に省く。`tcp` と `udp` の URL には非ゼロのポートを明示する。`https://[::1]/` と `https://[::1]:443/` の `authority.port` はともに `Some(443)` で、正規化した文字列は `https://[::1]/` になる。

待ち受けを設定する `listen_address` には `"127.0.0.1:0"` を指定できる。接続先を設定する `url` には `"https://[::1]/"` のような URL を指定する。待ち受けのポート番号は `SocketAddress` と `local_address` で扱う。 [数値アドレス](#51-stdnetaddr-と-stdnetnaming) [`std.net.udp`](#8-stdnetudp)

**所有権と返却値。** 4操作の入力は呼出し中だけ借用し、返却値は所有された値として受け取る。`parse` / `build`の成功・失敗後も入力値を再利用できる。共有所有、返却文字列、失敗値の解放は次の規則で読む。

- runtimeの`Url` carrierは不透明な共有所有値であり、`parse` / `build`の`Ok` payloadが最後にdropされた時点で内部URL registry entryを一度だけ解放する。`Result`のcopyは外側ownerをretainし、pattern payloadから複製した`Url`も独立ownerとしてretainする。
- `Url.to_text`は`Url`をcall中だけborrowし、正規化済み文字列を独立した`string` ABI値として返す。返却文字列は入力`Url`のdrop後も読み取り可能であり、内部registryの記憶領域を借用しない。
- `parse` / `build`の失敗値は所有された`UrlError` recordであり、`Result`の最終dropが`kind`、`message`、`diagnostic_key`を再帰的に解放する。

**相対参照の解決。** 基準URLと参照文字列の借用、成功時の独立性、対応schemeと長さの境界を合わせて確認する。

- `Url.resolve`は`base`と`reference`をcall中だけborrowし、RFC 3986のrelative-reference merge、dot-segment除去、query/fragment置換を行う。成功時は入力から独立したowned `Url`を返す。`http` / `https` / `tcp` / `udp` / `ws` / `wss`以外のabsolute scheme、64 KiBを超えるreference、正規化後64 KiBを超えるURLは`UrlError`とする。

**失敗値。** `UrlError`は失敗の種類、説明、診断キーを保持する。次の宣言はそのフィールドと9種類の`UrlErrorKind`を示す。

```reml
type UrlError = {
  kind: UrlErrorKind,
  message: string,
  diagnostic_key: string,
}

enum UrlErrorKind =
  | InvalidScheme
  | InvalidHost
  | InvalidPort
  | InvalidPath
  | InvalidQuery
  | InvalidFragment
  | MissingAuthority
  | UnsupportedScheme
  | InvalidEncoding
```

構築式とパターンでは `UrlErrorKind.InvalidScheme` のように書く。

上記の正規化・scheme・上限と実装経路、公開フィールド/構築権限・owner、診断とengine / targetの対応は実行台帳のF365で照合する。内部の表現や限定的な検証結果から、公開契約を縮小したり、すべての環境での適合を推定したりしない。

## 6. `std.net.http`

HTTP の要求を組み立てて送り、応答を受け取る。効果とcapabilityは[§4](#4-効果タグと-capability)、URLは[URL の解析と構築](#url-の解析と構築)と読み合わせる。

```reml
use std.net.http as Http

fn fetch(url: Url, config: ClientConfig, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async} {
  let client = try Http.client(config)
  let request = Http.header(Http.request(HttpMethod.Get, url), "Accept", "text/plain")
  Http.send(client, request, options)
}
```

| 操作 | 役割と返値 | 効果 |
| --- | --- | --- |
| `Http.client` | `ClientConfig` を検証して `Result<Client, HttpError>` を返す | `@pure` |
| `Http.request` | メソッドと URL から、ヘッダーと本文が空の `Request` を作る | `@pure` |
| `Http.header`、`Http.query`、`Http.body` | 元の要求を変えずに、ヘッダー、クエリー、本文を加えた新しい `Request` を返す | `@pure` |
| `Http.send` | 要求を送り、応答全体を受け取る | `!{net, io.async}` |
| `Http.get` | URL への GET を組み立てて送る | `!{net, io.async}` |
| `Http.get_json` | GET の応答本文を `Json` として読む | `!{net, io.async}` |

以下は公開型と署名の宣言である。

```reml
enum HttpMethod = Get | Post | Put | Patch | Delete | Head | Options

type Request = {
  method: HttpMethod,
  url: Url,
  headers: Map<string, string>,
  body: bytes,
}

type Response = {
  status: int,
  headers: Map<string, string>,
  body: bytes,
}

type ClientConfig = {
  timeout_ms: Option<int>,
  max_redirects: int,
  default_headers: Map<string, string>,
}

type RequestOptions = {
  max_body_bytes: uint,
  max_json_depth: uint,
  cancellation: Cancellation,
}

type Client

fn std.net.http.client(config: ClientConfig) -> Result<Client, HttpError>
fn std.net.http.request(method: HttpMethod, url: Url) -> Request
fn std.net.http.header(request: Request, name: string, value: string) -> Request
fn std.net.http.query(request: Request, name: string, value: string) -> Request
fn std.net.http.body(request: Request, body: bytes) -> Request
fn std.net.http.send(client: Client, request: Request, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async}
fn std.net.http.get(client: Client, url: Url, options: RequestOptions) -> Result<Response, HttpError> !{net, io.async}
fn std.net.http.get_json(client: Client, url: Url, options: RequestOptions) -> Result<Json, HttpError> !{net, io.async}
```

**型と構築条件。** 次の5つのrecordは読み取り専用であり、フィールド再代入を認めない。利用者が入力を構築する型と、操作結果から取得する型を分ける。

| 型 | 値の取得・構築 | 読み合わせること |
| --- | --- | --- |
| `ClientConfig` | 利用者がrecord literalで構築する | 入力recordの寿命と、client内のheader保持を区別する |
| `Request` | `Http.request` などの操作、またはrecord literalで構築する | `Url`・headers・bodyの所有と、request呼出し中の借用 |
| `RequestOptions` | 利用者がrecord literalで構築する | 送信ごとの上限と取消し |
| `Response` | 操作結果から取得する。raw record literalからの構築は認めない | 親`Result`と、保持したnested ownerの寿命 |
| `HttpError` | 失敗結果から取得する。raw record literalからの構築は認めない | `status`・`cause`を含む全フィールドの所有 |

**基本の値。**

- `Request.body` は空バイト列を許容する。
- `Response.status` は `100..=599` を想定する。
- `Request.url` は `std.net.url` の `Url` 型を使う。

macOS arm64 の LLVM AOT では、`Text.utf8.encode("")` を格納した `Request` と `Http.request` で作った `Request` の両方で、長さ0の本文を送信できる。 公開のループバック対照

**要求の組み立て。** `header`、`query`、`body` は入力を呼出し中だけ借用し、独立した `Request` を返す。元の要求はそのまま使える。

- `header` は、同じ綴りの名前があれば値を置き換える。名前は空でないASCIIトークン、値はCR/LFを含まないものでなければならない。組み立てた時点では調べず、`send` が接続の前に `ProtocolViolation` と `net.http.invalid_header` を返す。record literalで作った要求も同じように調べる。
- `query` は、名前と値のUTF-8バイト列をパーセントエンコードし、URLにあるクエリーの後ろへ加える。フラグメントは変えない。
- `Host`、`Content-Length`、`Connection` は送信時に決め、利用者の指定を使わない。

**上限と取消し。** `RequestOptions` は送信ごとに渡す。

- `max_body_bytes` と `max_json_depth` は1以上でなければならない。0なら通信せずに `net.http.invalid_body_limit` または `net.http.invalid_json_limit` を返す。
- 応答の本文が `max_body_bytes` を超えると、本文を捨てて `BodyTooLarge` と `net.http.body_too_large` を返す。
- `get_json` は本文の上限を先に調べ、UTF-8とJSONを検証する。JSONとして読めなければ `net.http.invalid_json`、入れ子が `max_json_depth` を超えれば `net.http.json_depth_exceeded` を返す。
- 取消し済みの `cancellation` を渡すと、接続せずに `net.http.cancelled` を返す。接続、送信、受信の待機中の取消しでも同じ診断キーを返す。

**Clientの所有と呼出し中の借用。**

- `Client` は実装表現を公開しない一意所有handleであり、暗黙cloneを禁止する。直接の再束縛は所有権をmoveし、移動元の再利用はfrontendの安定診断`ownership.unique.use_after_move`として拒否し、backend/runtimeへ到達させない。
- `Http.send` は`Client`と`Request`をcall中だけborrowし、送信の成否にかかわらず両者の所有権を消費しない。呼出後も同じ`Client`を利用でき、入力`Request`は失敗や取消しの後も送り直せる。`Request`とその`Url`は呼出側のscopeで通常どおり解放する。handleはlexical scope終了時にversioned lifecycle ABIで閉じ、明示closeとdrop fallbackが重なっても実資源の解放は一度だけとする。

**結果と失敗。** 成功値と失敗値は、それぞれが保持するフィールドを再帰的に所有する。

- `Http.send`の返却値はowned `Result`である。成功時の`Response` recordは`body`、`headers`、`status`を再帰的に所有し、外側`Result`のcopyは`inc_ref`、各ownerのscope終了は`dec_ref`で閉じる。recordから保持したnested ownerは外側`Result`を先にdropしても有効であり、最後のownerがdropされた時点で一度だけ解放する。
- 失敗時の`HttpError` recordは`cause: Option<NetError>`を含む全fieldを再帰的に所有する。connection failureで`cause.url`を設定する場合、その`Url`は独立したforeign ownerとしてURL registry entryを保持し、`HttpError`の最終dropから再帰的に解放する。元の`Request.url`のownerとは独立しており、一方のdropが他方を無効化してはならない。

**handleとconfigの検証。** client生成の返値、設定の検証時点、安定した診断キーを分けて確認する。

- close済み・異種・未登録handleによるrequestは`net.http.invalid_client`へ固定し、raw pointerをdereferenceしない。`ClientConfig.default_headers`はclient構築時に所有済み値へ写し、入力recordの寿命に依存させない。
- `Http.client` は `timeout_ms` が指定されていれば正であること、`max_redirects` が `0..=20` に収まること、既定ヘッダー名が空でないASCIIトークンで値にCR/LFがないことを生成時に検証する。不正な設定は `ProtocolViolation` と `net.http.invalid_client_config` を返す。
- 以前の `Http.try_client` は `Http.client` にまとめた。設定を検証せずに `Client` を返す入口はない。

**失敗型。** `HttpError` は、失敗の分類と、その試行で観測できた送受信の進行状況を保持する。

```reml
type HttpError = {
  kind: HttpErrorKind,
  message: string,
  diagnostic_key: string,
  status: Option<int>,
  cause: Option<NetError>,
  progress: HttpRequestProgress,
  response_headers: Option<Map<string, string>>,
}

enum HttpRequestProgress = Unknown | NotSent | PossiblySent | ResponseStarted

enum HttpErrorKind =
  | Timeout
  | ConnectionFailed
  | InvalidResponse
  | RedirectLoop
  | BodyTooLarge
  | TlsUnavailable
  | ProtocolViolation
  | InvalidUrl
```

LLVM はネイティブの `HttpError` と `cause` 内の `NetError` を公開レコードに変換し、数値として保存された種別を対応するコンストラクタに組み立てる。呼出し側から `diagnostic_key` と `message` をそれぞれ取得できる。 公開の失敗対照

| `progress` | 呼出し側が分かること |
| --- | --- |
| `NotSent` | 設定・要求の検証や接続で失敗するなど、試行がHTTP要求の書き込みに達していない。 |
| `PossiblySent` | HTTP要求の書き込みに達した。相手側の受理や処理が確定したかは分からない。 |
| `ResponseStarted` | 応答のバイトを受け取った。構文を確認できた最終ステータスを `status` に、全体を解析できた最終ヘッダーを `response_headers` に保持する。 |
| `Unknown` | 試行がどこまで進んだかを確認できない。今の `std.net.http` の操作は返さない。 |

`Content-Length` の長さに達する前に本文が途切れた場合や、chunked応答の終端がない場合は、`net.http.incomplete_response` と `ResponseStarted` を返す。途中の本文は成功値として公開しない。例えば201のステータスと `Location` が分かっていれば、呼出し側は作成した資源を照会できる。再送の判断には、進行状況、操作の冪等性、本文の再現可否、呼出し側の方針を合わせて使う。 [N91の採用仕様](decisions/rationale.md#n91-通信エラーと要求を再送できる条件) [HTTP/1.1のメッセージ長](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3)

**タスクの取消し。** 実行中のタスクが取り消されると、HTTPの送信は、接続・送信・受信のどの待機からも `HttpErrorKind.Timeout` と診断キー `net.http.cancelled` を持つ `Err` で戻る。`RequestOptions` に別の `Cancellation` を渡していても同じである。`Tcp.connect`、`Tcp.accept`、`Tcp.read`、`Tcp.write`、`Udp.send_to`、`Udp.receive_from` は、渡した `Cancellation` の取消しと同じ `NetErrorKind.Timeout` と `net.cancelled` を返す。 [通信の待機を取り消す例](../../../tools/reml/tests/fixtures/task_spawn/cancel_network.reml)

<a name="std-net-http-migration"></a>

**以前の名前からの書き換え。** パッケージ `reml-official-net` の依存と `use package(…).official.net` を消し、`use std.net.http as Http` と書く。

| 以前 | 今 |
| --- | --- |
| `Http.request(client, request)` | `Http.send(client, request, options)` |
| `Net.http.request`、`header`、`query`、`body`、`send`、`get`、`get_json`、`client` | `Http` の同じ名前の操作 |
| 型 `Body`、`HeaderName`、`ClientOptions` | `bytes`、`string`、`ClientConfig` |
| `Net.http.read_body`、`body_stream` | `response.body` を読む |
| `Net.http.close` | 不要。`Response` は使い終わると解放される |
| 診断キー `official.net.http.invalid_client_options` | `net.http.invalid_client_config` |
| そのほかの診断キー `official.net.http.*` | `net.http.*` |

署名の適合、config検証・timeout/redirect、capability、成功/失敗のownerとengine / targetの対応は実行台帳のF367で照合する。adapterの意味を新たに選んだり、限定的なHTTP/TLS証拠を全transportの保証へ広げたりしない。

## 7. `std.net.tcp`

TCP で接続し、待ち受け、読み書きする。接続先は [`std.net.addr`](#アドレスと名前解決) の `SocketAddress` で渡す。ホスト名は、先に `std.net.naming` で解決する。

```reml
type TcpStream
type TcpListener

type ListenOptions = { backlog: int, reuse_address: bool }
type ConnectOptions = { deadline: Option<Deadline>, cancellation: Cancellation }
enum ShutdownDirection = Read | Write | Both

fn std.net.tcp.bind(address: SocketAddress, options: ListenOptions) -> Result<TcpListener, NetError> !{net}
fn std.net.tcp.local_address(listener: TcpListener) -> Result<SocketAddress, NetError> !{net}
fn std.net.tcp.accept(listener: TcpListener, cancellation: Cancellation) -> Result<(TcpStream, SocketAddress), NetError> !{net, io.async}
fn std.net.tcp.connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError> !{net, io.async}
fn std.net.tcp.read(stream: TcpStream, max_bytes: uint, cancellation: Cancellation) -> Result<bytes, NetError> !{net, io.async}
fn std.net.tcp.write(stream: TcpStream, bytes: bytes, cancellation: Cancellation) -> Result<uint, NetError> !{net, io.async}
fn std.net.tcp.shutdown(stream: TcpStream, direction: ShutdownDirection) -> Result<(), NetError> !{net}
fn std.net.tcp.close(stream: TcpStream) -> Result<(), NetError> !{net}
fn std.net.tcp.close_listener(listener: TcpListener) -> Result<(), NetError> !{net}
```

| 操作 | 契約 |
| --- | --- |
| `bind` | 指定したアドレスで待ち受ける。ポートが `0` なら、空いているポートを OS が選ぶ。`backlog` は 1〜4,096 |
| `local_address` | 待ち受けている実際のアドレスを返す |
| `accept` | 接続を1つ受け付け、ストリームと相手のアドレスを返す |
| `connect` | 接続する。宛先のポート `0` は拒否する |
| `read` | 最大 `max_bytes` バイトを読む。届いた分だけを返すことがある。空の `bytes` は、相手が送信を終えたことを表す。`max_bytes` は 1〜16 MiB |
| `write` | 書けたバイト数を返す。渡した長さより少ないことがある。一度に渡せるのは 16 MiB まで |
| `shutdown` | 読み取り、書き込み、両方のどれかを終える。ソケットは閉じない |
| `close`、`close_listener` | ソケットを閉じる |

`std.net.http` と違い、`connect` と `bind` は URL を受け取らない。

### 所有と終了

`TcpStream` と `TcpListener` は、複製しても同じソケットを指す。どの操作も、渡した値を消費しない。

- 閉じると、すべての複製が使えなくなる。別のタスクで待っている `read`、`write`、`accept` は `net.socket.closed` で戻る。
- 閉じた後の操作と2回目の `close` も `net.socket.closed` になる。
- 閉じずに最後の値がなくなると、そのときにソケットを閉じる。
- `accept` で受け付けた接続は、`TcpListener` を閉じた後も使える。

### 取消しと期限

`accept`、`connect`、`read`、`write` は、渡した `Cancellation` が取り消されるか、実行中のタスクが取り消されると `net.cancelled` で戻る。`connect` の期限が過ぎると `net.deadline_expired` になる。どちらも `kind` は `Timeout` である。取り消した後も、`close` するまでは同じソケットを使える。

次の例は、自分自身に接続して4バイトを送る。

```reml
use std.net.tcp as Tcp
use std.text as Text

fn exchange(address: SocketAddress, cancellation: Cancellation) -> Result<string, NetError> !{net, io.async} {
  let listener = try Tcp.bind(address, { backlog: 8, reuse_address: true })
  let local = try Tcp.local_address(listener)
  let client = try Tcp.connect(local, { deadline: None, cancellation: cancellation })
  let (server, _) = try Tcp.accept(listener, cancellation)
  let _ = try Tcp.write(client, Text.utf8.encode("ping"), cancellation)
  let received = try Tcp.read(server, 1024 as uint, cancellation)
  Ok(Text.utf8.decode_lossy(received))
}
```

[実行できる例](../../../tests/examples/practical/std_net/tcp_echo/canonical.reml)

## 8. `std.net.udp`

UDP でデータグラムを送受信する。

```reml
type UdpSocket

type UdpOptions = { reuse_address: bool, broadcast: bool }
type Datagram = { bytes: bytes, peer: SocketAddress }

fn std.net.udp.bind(address: SocketAddress, options: UdpOptions) -> Result<UdpSocket, NetError> !{net}
fn std.net.udp.local_address(socket: UdpSocket) -> Result<SocketAddress, NetError> !{net}
fn std.net.udp.send_to(socket: UdpSocket, bytes: bytes, peer: SocketAddress, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<uint, NetError> !{net, io.async}
fn std.net.udp.receive_from(socket: UdpSocket, max_bytes: uint, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<Datagram, NetError> !{net, io.async}
fn std.net.udp.close(socket: UdpSocket) -> Result<(), NetError> !{net}
```

| 操作 | 契約 |
| --- | --- |
| `bind` | 指定したアドレスで開く。ポートが `0` なら、空いているポートを OS が選ぶ |
| `local_address` | 開いている実際のアドレスを返す |
| `send_to` | データグラムを1つ送り、送ったバイト数を返す。送れるのは 65,507 バイトまで。宛先のポート `0` は拒否する |
| `receive_from` | データグラムを1つ受け取り、内容と送信元を返す。`max_bytes` は 1〜65,507。それより長いデータグラムは `net.udp.datagram_too_large` になる |
| `close` | ソケットを閉じる |

`UdpSocket` の所有と終了、取消しと期限の規則は、[`std.net.tcp`](#所有と終了)と同じである。`Datagram` は操作だけが作る読み取り専用のレコードで、受け取った内容を所有する。

すべてのアドレスで待ち受けるときは `"0.0.0.0:0"` を渡す。相手に知らせるアドレスには、相手から届くホストと、`local_address` が返したポートを使う。

[実行できる例](../../../tests/examples/practical/std_net/udp_echo/canonical.reml)

### 実行できる環境

`std.net.tcp` と `std.net.udp` は、ネイティブの AOT で使える。MIR では `execution.mir.operation_unsupported`、WebAssembly では `target.wasm.runtime_symbol_unavailable` になる。

<a name="std-net-socket-migration"></a>

### 以前の名前からの移行

`std.net.socket` と、実行プロファイル `profile.net` の操作を `std.net.tcp` と `std.net.udp` にまとめた。パッケージ `reml-profile-net` の依存は要らない。

| 以前の書き方 | 今の書き方 |
| --- | --- |
| `std.net.socket.tcp`、`profile.net.tcp` | `std.net.tcp` |
| `std.net.socket.udp`、`profile.net.udp` | `std.net.udp` |
| `Tcp.connect(url)` | `Tcp.connect(address, { deadline: None, cancellation: cancellation })` |
| `Tcp.listen(url)` | `Tcp.bind(address, { backlog: 128, reuse_address: true })` |
| `Tcp.accept(listener)` | `Tcp.accept(listener, cancellation)` |
| `Tcp.read(stream, n)`、`Tcp.write(stream, bytes)` | 最後に `cancellation` を足す。件数は `uint` になった |
| `TcpListener.close(listener)` | `Tcp.close_listener(listener)` |
| `Udp.bind(url)` | `Udp.bind(address, { reuse_address: false, broadcast: false })` |
| `Udp.recv_from(socket)` | `Udp.receive_from(socket, max_bytes, None, cancellation)` |
| `Udp.send_to(socket, bytes, peer)` | 最後に期限と `cancellation` を足す |
| `SocketAddr` | `SocketAddress` |
| `ShutdownMode` | `ShutdownDirection` |
| `profile.net.*` の診断キー | `net.*` |

`udp://127.0.0.1:9000` のような URL は、`Addr.parse_socket("127.0.0.1:9000")` に書き換える。取り消す予定がないときの `Cancellation` は `scope jobs { Task.cancellation(jobs) }` で作れる。

`profile.net.local` の `bind` と `connect` はなくした。開いた後に読み書きする操作がなかったためである。

## 9. `NetError`

ネットワーク操作が返す失敗値と、それを診断・監査へ渡す契約を分けて読む。

| 対象 | 本章で確認すること | 関連する正本 |
| --- | --- | --- |
| `NetError` | TCP / UDP / HTTP下位失敗の値・分類・所有権 | 本節と各操作の失敗条件 |
| `Diagnostic` | 診断への射影、`Net` domain、表示・発行の責務 | [std.errors](../errors/reference.md)、[診断・監査・権限](../../../runtime/reference/diagnostics-audit-capabilities.md) |
| 監査metadata | 操作のイベント語彙、該当キー、欠落warning | [§10](#10-監査ログと診断キー)と監査metricsガイド |

```reml
type NetError = {
  kind: NetErrorKind,
  message: string,
  diagnostic_key: string,
  retryable: bool,
  url: Option<Url>,
}

enum NetErrorKind =
  | DnsFailure
  | ConnectionRefused
  | ConnectionReset
  | Timeout
  | NetworkUnreachable
  | InvalidAddress
  | PermissionDenied
  | ProtocolViolation
  | Unsupported
```

**失敗値の読み方。**

| フィールド | 型 | 役割 |
| --- | --- | --- |
| `kind` | `NetErrorKind` | 操作の失敗を表す。権限の不足は `PermissionDenied` |
| `message` | `string` | 失敗の説明を保持する |
| `diagnostic_key` | `string` | 診断キーを保持し、診断への射影時に対応を確認する |
| `retryable` | `bool` | 呼出し側がretry policyを判断する材料とする |
| `url` | `Option<Url>` | 失敗に付随するURLがある場合に保持する |

`NetError`はネットワーク操作が生成する読み取り専用recordである。フィールドを投影できるが、raw record literalによる構築や再代入は認めない。owned recordは文字列と内部の`Url` ownerを再帰所有する。

`NetErrorKind` は上記の閉じた和型です。権限の不足は `PermissionDenied` で表します。旧綴りの経緯と現行catalog・frontendでの受理範囲は、P13とP20bの記録を参照します。 [P13の決定](decisions/p13-011-net-reopen-judgment.md)

**適用範囲と呼出し側の責務。**

- `NetError` は TCP / UDP / HTTP 下位失敗の共通基底として扱う。
- `retryable` は呼び出し側の retry policy 判定に使う。
- diagnostics への射影は `std.errors.diagnostic` / 診断の出力を参照し、本章に report transport を持ち込まない。

`retryable`を使った具体的な再試行手順は呼出し側のpolicyであり、本節は自動再試行を定めない。分類・キー・URLの診断射影、旧綴りとABIの整合は実行台帳のF370で追跡する。

## 10. 監査ログと診断キー

ここでは、ネットワーク操作の監査語彙と最小metadataを定める。失敗値の返却、`Diagnostic`への射影、監査イベントの記録、report transportの実行はそれぞれの責務として確認する。

**最小語彙と初期イベント。**

- `Diagnostic.domain = Net` を既定とし、監査の記録の metadata には `net.url`, `net.method`, `net.status`, `net.request_bytes`, `net.response_bytes`, `net.elapsed_ms`, `net.peer`, `net.listen_port` の該当項目を残す。
- `event.kind` は `net.http.start`, `net.http.request`, `net.http.response`, `net.http.finish`, `net.tcp.connect`, `net.tcp.listen`, `net.udp.send`, `net.udp.receive` を初期イベント集合とする。

| metadataのまとまり | 該当するキー |
| --- | --- |
| URL・HTTPの操作と結果 | `net.url`, `net.method`, `net.status` |
| 送受信量 | `net.request_bytes`, `net.response_bytes` |
| 経過時間 | `net.elapsed_ms` |
| 通信相手・待受けport | `net.peer`, `net.listen_port` |

「該当項目」と、各イベントで必須となるキー集合を区別する。8キーすべてを全イベントへ一律に要求したとは読まない。初期イベント集合の列挙も、全provider・全engineでの発火実証を意味しない。

**HTTPの呼び出しと試行。** 呼び出しごとに一つの UUID を発行し、その呼び出しの `AuditEnvelope.audit_id` に設定する。同じURLに対する並行呼び出しにもそれぞれ別のIDを割り当てる。

| イベント | 記録の時点 | `net.attempt` |
| --- | --- | --- |
| `net.http.start` | HTTP呼び出しの開始 | `null` |
| `net.http.request` | 一試行で要求の書き込みを完了 | 1から始め、同一呼び出し内で試行ごとに加算する |
| `net.http.response` | 一試行で応答の読み取りを完了 | 対応する試行番号 |
| `net.http.finish` | 呼び出しが終了した時点に一件 | 最後の試行番号、試行前に終了した場合は `null` |

4イベントは `net.url`、`net.method`、`net.status`、`net.request_bytes`、`net.response_bytes`、`net.elapsed_ms`、`net.attempt` を持つ。終了イベントには `net.outcome` と `error.code` も付ける。終了時のステータスと本文バイト数は最後の試行で取得した値とする。要求の本文バイト数はソケットへ書き込んだ分、応答の本文バイト数は読み取ってフレーミングを除いた分を数える。本文の取得が途中で止まっても、判明したステータスと取得済みバイト数を記録する。不明な値は `null`、実測がゼロの場合は `0` を記録する。

`net.outcome` は応答受信完了 `response_complete`、通信失敗 `transport_error`、期限切れ `timed_out`、利用者による取消し `cancelled`、試行前の入力や権限の拒否 `rejected` のいずれかとする。全本文を受け取った後に本文の上限やJSONの変換で失敗した場合は `response_complete` と該当の `error.code` を併記する。呼び出しの通信結果は終了イベントから集計する。 [採用仕様 N92](decisions/rationale.md#n92-ネットワーク監査の相関と終了結果の集計) [監査集計の手順](../../../docs/guides/tooling/audit-metrics.md#httpの終了結果の集計)

**ネイティブの `std.net.tcp.connect`。** 提供元では、`net.tcp.connect` の登録、現在の実行への付与、Stable以上のStage、`net` の許可範囲と提供状態を接続直前に照合する。拒否は `NetErrorKind.PermissionDenied` を持つ `NetError` として返す。権限を確認した後にOSが接続を拒否した場合は `NetErrorKind.ConnectionRefused` を返す。関数自体に `@requires_capability` がある場合は、関数に入る前の権限照合も行う。

`REML_EFFECT_LOG_PATH` で効果ログを指定すると、`capability_check` と `net.tcp.connect` を共通の `capability.id` で追える。関数に入る前の判定は `capability.source = "native-launch"`、接続開始時の判定は `capability.source = "native-operation"` とし、要求Stageと取得できたStageを記録する。提供元から返す接続結果の `net.outcome` は `success` または `error` とし、失敗時は返した診断キーを `error.code` に記録する。入力が数値ソケットアドレスのため `net.url` は `null` とし、権限を確認して接続先を得られた場合は `net.peer` に記録する。

**キーの欠落と運用。**

- 必須メタデータが欠落した場合は `net.audit.missing_metadata` を `Warning` として記録する。
- `net.audit.missing_metadata` の検出手順、CI 判定、`null` と完全欠落の区別は `docs/guides/tooling/audit-metrics.md` を正本とする。

値を取得できない場合に`null`を保持したキーと、キー自体の完全欠落を区別する。値が`null`であることだけを理由に、キー欠落の`net.audit.missing_metadata`を追加しない。これは、`null`が業務上有効な値であることや、通信の成功を保証する規則ではない。検出・集計・CI判定は[監査metricsガイド](../../../docs/guides/tooling/audit-metrics.md#net-監査メタデータ欠落の運用)へ進む。

**照合中の実装境界。** イベントごとの必須キー、`Diagnostic.domain = Net`と監査の`event.domain`、キー欠落warningと完成済み診断への射影は同一視しない。providerの発火箇所、通常イベントとwarningの順序、grant拒否・失敗時の記録、運用validatorの経路をF370で対応付ける。

大きい HTTP / UDP 使用例や timeout / retry を含む運用例は、本章の正本範囲に含めず `docs/guides/` と `examples/` 側で扱う。

### 10.1 `http` / `socket` / `naming` の境界

監査語彙の整合先と、運用の手順を定める先を次のように読む。

| 関心 | 語彙・契約の整合先 | 本章から進む先 |
| --- | --- | --- |
| HTTPの操作・応答 | `std.net.http` | [§6](#6-stdnethttp) |
| peer / port / listen / bind / connect | `std.net.tcp`、`std.net.udp` | [TCP §7](#7-stdnettcp)、[UDP §8](#8-stdnetudp) |
| DNS / resolver / authority解決 | `std.net.naming` | 本章の[アドレスと名前解決](#アドレスと名前解決) |
| transport / retry / timeout / queueの運用 | `std.concurrency.*` | [std.concurrency](../concurrency/reference.md) |

- HTTP level の監査語彙は `std.net.http` と整合する。
- peer / port / listen / bind / connect など socket level の語彙は `std.net.tcp` と `std.net.udp` に整合する。
- DNS / resolver / authority 解決に関する語彙は `std.net.naming` と整合する。
- transport、retry、timeout、queue 運用そのものは `std.concurrency.*` を参照する。

同じ操作に関係する語彙でも、ネットワークの失敗分類、監査metadata、並行実行の運用手順を一つの契約へまとめない。規則・provider・targetごとの対応はF364・F370で追い、監査の記録だけを通信・権限検査・配送の証明にはしない。

## 11. 配置方針

`std.net` は利用者が直接参照する基本章として配置する。
理由は次の通りである。

- URL 解析や最小 HTTP client / TCP / UDP は、利用者が直接触れる基礎 API に近い。
- capability、監査、async 連携は 診断・監査・権限の契約や `std.concurrency.*` と相互参照すれば十分であり、章自体を制度・高度系列へ移す必要はない。
- `std.io` / `std.path` と同じく、利用者向けの基本導線として置くほうが学習導線が自然である。

本章を基本章として読むときは、個別の契約と、他章へ進むための導線を次のように使い分ける。

| 読む目的 | 本章で確認すること | 詳細へ進む入口 |
| --- | --- | --- |
| ネットワーク操作を使う | URL・名前解決・HTTP・TCP / UDPの型、失敗、所有権 | [§2の読順](#2-本章の読み方)から個別節へ進む |
| 権限・監査・非同期運用を読み合わせる | ネットワーク側の条件と担当する正本 | [§1の責務分担](#1-位置付け)から参照先へ進む |
| 他の基本章と学ぶ | `std.io` / `std.path`との関係と章の配置 | [標準ライブラリoverview](../stdlib-overview.md)へ戻る |

これは章の配置と読順の説明であり、公開APIの移動・削除やtargetの対応状況を変えるものではない。基本面とpackage、型・効果・所有権・失敗・監査の未解決な対応は実行台帳のF362〜F367、F370で追跡する。章内の確認済み範囲と、意味・実装の残件を分けて再訪する。
