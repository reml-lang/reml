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
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.diagnostics`, `std.system.audit`, `std.system.runtime`, `std.concurrency`, `std.io`, `std.text`, `std.platform.*` |
| 相互参照 | [標準ライブラリ overview](../stdlib-overview.md), [`std.io`](../io/reference.md), [`std.errors`](../errors/reference.md), [`std.system`](../system/reference.md), [`std.concurrency`](../concurrency/reference.md) |

「ドラフト」は文書の成熟度を示す。個別APIの公開契約・実装状況・engine / targetごとの検証範囲は、それぞれの本文と対応記録で確認する。章の分類だけから、すべての操作が未実装または全面対応済みとは判断しない。

効果タグは本章で扱う操作の分類であり、すべての呼出しに3タグを一律に要求する一覧ではない。URL解析などの純粋操作と、DNS・接続・送受信を行う操作の違いは[§4](#4-効果タグと-capability)を参照する。必要な効果、capabilityの要求と実際のgrant、実行環境での提供は分けて確認する。

契約参照モジュールは規則を読み合わせる先であり、利用者のimportや実装のlink依存の一覧とは区別する（[標準ライブラリの概要 §0](../stdlib-overview.md#0-仕様メタデータ)）。

## 1. 位置付け

本章が定めるネットワークの基本契約と、他章・製品仕様へ委ねる責務を分けて読む。

- 本章は `std.net` の正本章である。
- `std.net` は URL、HTTP、socket、naming の入口であり、移植的ネットワーク API の正本を担う。
- 安全性優先で、失敗は `Result` と明示的な error 型で返す。
- diagnostics の基本モデルは `std.errors.diagnostic`、report / transport は `std.system.diagnostics`、監査相関は `std.system.audit` を参照する。
- capability gate や実行環境への接続は `std.system.runtime` を参照し、async transport や timeout / retry 運用は `std.concurrency.*` を参照する。
- socket や handle が platform と接続しても、移植的ネットワーク API の意味論自体は本章に残す。
- HTTP サーバーや TLS の厚い抽象は後続段階で拡張する。

| 確認したいこと | 担当する正本 | 読み合わせる範囲 |
| --- | --- | --- |
| URL、名前・アドレス、HTTP、TCP / UDPの基本契約 | 本章の[アドレス・名前解決・URL](#5-アドレス名前解決url)以降 | 公開入口、型・失敗・所有権、個別の利用条件 |
| 診断の基本モデル | [`std.errors.diagnostic`](../errors/reference.md#8-stderrorsdiagnostic) | 失敗を共通診断へ写すモデル |
| 診断の提示・report / transportと監査相関 | [`std.system`](../system/reference.md) | `std.system.diagnostics`と`std.system.audit`の責務 |
| capability gateと実行環境への接続 | [std.system §22](../system/reference.md#22-stdsystemruntime-stage-と-capability-検証) | 要求・grant・Stageと検証主体 |
| async transport、timeout / retry、scheduler / pool運用 | [`std.concurrency`](../concurrency/reference.md) | ネットワーク操作と非同期運用の境界 |
| OS固有のsocket・handleと内部provider | [`std.platform`](../platform/reference.md) | 移植的な意味論とOS固有契約の接続 |

**基本章と製品仕様の境界。** HTTPのcompatibility forwarderとpackageの利用条件は[§6](#6-stdnethttp)・[`official.net`](../../plugins/net/reference.md)を読み合わせる。TCP / UDPと明示importするruntime-profileの関係は[§7.1](#71-profilenettcp-への製品境界)・[§7.2](#72-profilenetlocal--profilenettcp-正準契約)・[§8.1](#81-profilenetudp-への製品境界)を参照する。上の拡張方針、個別に確定したpackage / profileの契約、targetごとの実証範囲を区別し、名前の対応だけで提供済みとは判断しない。

文書の成熟度、基本APIと製品境界、型・効果・capability・ownerとengine / targetの実装対応は実行台帳のF362で追跡する。内部Rust moduleやcatalogの登録、過去の限定的な検証記録は、それぞれが示す範囲で確認する。

## 2. 本章の読み方

まず、基本契約を探す入口と、別の正本へ委ねる運用・実装の境界を確認する。

- `std.net` の契約は本章にまとめる。
- URL、HTTP、TCP / UDP、socket、監査キーの最小語彙を本章から案内する。
- transport・scheduler・pool 運用は `std.concurrency.*` の正本を参照し、本章ではネットワーク契約との境界だけを定義する。
- raw socket や OS 固有オプションは `std.platform.*` や internal 実装側へ送る。

| 確認したいこと | 読む範囲 |
| --- | --- |
| 初期範囲とAPI系列の読み分け | [§3](#3-初期-api-範囲)・[§3.1](#31-sibling-章への読み分け) |
| 効果と通信に必要なcapability | [§4](#4-効果タグと-capability) |
| URL、アドレス、名前解決 | [URL の解析と構築](#url-の解析と構築)・[アドレスと名前解決](#アドレスと名前解決) |
| HTTPの基本型とclient | [§6](#6-stdnethttp) |
| TCP / UDPの資源と操作 | [§7](#7-stdnetsocket-tcp)・[§8](#8-stdnetsocket-udp) |
| 共通の失敗・監査・診断キー | [§9](#9-neterror)・[§10](#10-監査ログと診断キー) |

## 3. 初期 API 範囲

以下の初期範囲、主要契約の所在、下位領域の見取り図を分けて読む。系列名だけでimport先や実装の提供範囲を決めず、個別の公開名・型・利用条件を確認する。

初期フェーズで扱うのは次である。

- `std.net.url`
- `std.net.http`
- `std.net.socket`
- `std.net.naming`

主要シグネチャと error 契約は本章へ移管済みである。
大きい使用例と運用手順は、必要に応じて `docs/guides/` と `examples/` へ分配する。

実践手順の入口は[std-net-basics.md](../../../docs/guides/runtime/std-net-basics.md)と[実用サンプルのREADME](../../../tests/examples/practical/std_net/README.md)を参照する。サンプルが前提にするendpoint・fixture・能力・targetを確認し、検査結果と実際の通信結果を分けて読む。

**下位領域の見取り図。** 次の名前は責務を探すための分類であり、独立した仕様ファイルや、全APIが提供済みであることを示す一覧ではない。

- 下位章の見取り図: `std.net.addr`, `std.net.socket`, `std.net.url`, `std.net.http`, `std.net.websocket`, `std.net.mime`, `std.net.naming`

見取り図のWebSocket・MIMEを含む分類と、実際の公開パス・正本・提供範囲の対応は実行台帳のF363で照合する。記載した系列名だけから、互換aliasや新しい公開入口を補わない。

### 3.1 sibling 章への読み分け

次の規則で、基本契約、名前解決、製品仕様、内部transportの担当を確認する。

- URL の構文・正規化・authority は `std.net.url` を前提に読む。
- request / response / header / status / client 基本契約は `std.net.http` を前提に読む。
- TCP / UDP / socket address / socket option は `std.net.socket` を前提に読む。
- DNS や名前解決ポリシーは `std.net.naming` 側へ送る。
- transport 実体や raw socket は `std.platform.*` または internal 実装側へ送る。

| 系列・関心 | 本文・正本への入口 | 読み分けること |
| --- | --- | --- |
| URL | [URL の解析と構築](#url-の解析と構築) | 構文・正規化・authorityと、通信に依存する操作の条件 |
| アドレスと名前解決 | [アドレスと名前解決](#アドレスと名前解決) | 純粋な解析・整形と、DNS / resolverを利用する操作 |
| HTTP | [§6](#6-stdnethttp)・[`official.net`](../../plugins/net/reference.md) | 基本型とclient、別IDを持つpackageの公開契約・明示import条件 |
| TCP / UDP | [§7](#7-stdnetsocket-tcp)・[§8](#8-stdnetsocket-udp) | socketの基本契約と、各節で示すruntime-profileの利用条件 |
| WebSocket | [公式ネットワークパッケージ §6](../../plugins/net/reference.md#6-websocket-api) | 見取り図の区分と、`official.net.websocket`の具体的な公開名・package条件 |
| MIME | F363の照合事項 | 本章には個別署名を列挙していないため、正本・公開面・提供範囲の対応を確認する |

上表は見取り図を読むための導線である。`std.net.*`の名前とpackage / profileの名前の対応を、同じAPI IDや同じ署名を持つaliasとみなさない。元の契約を保つ条件と移行の境界は、対応する個別節で確認する。

## 4. 効果タグと capability

本節では、操作が持つ効果、利用に必要なcapability、検証と監査の担当を分けて読む。効果を宣言することと、実行に必要な権限を付与されることは別の条件である（[効果と安全性](../../../spec/control/effects.md)）。

`effect {net}` は DNS 解決、接続、送受信、ネットワーク構成に依存する URL 検証を含む。

`std.net` の API は原則として `effect {net}` を要求し、必要に応じて `effect {io}` / `effect {io.async}` を併記する。

- `effect {net}` を伴う操作は `std.system.audit` の metadata に `net.*` キーを残す。
- `std.net.url.parse` / `build` は `@pure` とし、URL 解析だけでは `effect {net}` を要求しない。
- 初期 capability は `net.http.client`, `net.tcp.connect`, `net.tcp.listen`, `net.udp.bind`, `net.udp.send` を対象とする。
- capability gate の詳細は `std.system.runtime` を参照し、本章はネットワーク側の最小 capability 語彙を定義する。

| 確認する条件 | 読み分けること | 詳細への入口 |
| --- | --- | --- |
| `effect {net}` | DNS・接続・送受信などの作用と、純粋な解析・整形を区別する | [URL の解析と構築](#url-の解析と構築)・[アドレスと名前解決](#アドレスと名前解決)と各操作の契約 |
| `effect {io}` / `effect {io.async}` | 必要な追加効果を操作ごとに確認する。本章の3タグを全呼出しへ一律に課さない | 個別APIの署名・利用条件、[効果と Capability](../../../spec/control/effects.md) |
| `@pure` | 上記の`parse` / `build`はURL解析だけでは`net`を要求しない。他の操作も個別の純粋性の規定を読む | [URL の解析と構築](#url-の解析と構築)と[アドレスと名前解決](#アドレスと名前解決) |
| capability | 初期5語彙、各操作の要求、実際のgrantとStageを分けて確認する | [std.system §22](../system/reference.md#22-stdsystemruntime-stage-と-capability-検証)と各操作の契約 |
| 監査 | `net`を伴う操作の監査metadataと、通信そのものの結果を区別する | [§10の監査ログと診断キー](#10-監査ログと診断キー)、[`std.system.audit`](../system/reference.md) |
| 実行環境 | 効果・権限の条件に加え、利用するAPI・provider・engine / targetの提供範囲を確認する | 個別APIの契約と[std.system §22](../system/reference.md#22-stdsystemruntime-stage-と-capability-検証) |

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

**数値アドレスと型。** `SocketAddress`と`ResolveOptions`は、利用者が公開record literalで構築できる読み取り専用の値であり、フィールド再代入を認めない。数値IPを保持する型と、DNS名を保持できる互換型を区別する。

- `IpAddress`はDNS名を含まない正準IPv4/IPv6値である。IPv4は先頭0を持たないdotted decimal、IPv6はRFC 5952の小文字・最長zero-run圧縮へ正規化する。IPv6 zone identifierはportable面では受理しない。
- `SocketAddress`は`IpAddress`と`0..=65535`のportを所有する。IPv6の文字列表現は必ず`[address]:port`、IPv4は`address:port`とする。既存transport APIの`SocketAddr { host: string, port: int }`は互換面として保持し、暗黙変換しない。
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

待ち受けを設定する `listen_address` には `"127.0.0.1:0"` を指定できる。接続先を設定する `url` には `"https://[::1]/"` のような URL を指定する。待ち受けのポート番号は `SocketAddress` とプロファイルの `local_address` で扱う。 [数値アドレス](#51-stdnetaddr-と-stdnetnaming) [UDPの移行例](#81-profilenetudp-への製品境界)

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

本節は、基本clientの生成とHTTP requestの実行、入力と結果の所有権、失敗、互換面と製品仕様の境界を定める。効果とcapabilityは[§4](#4-効果タグと-capability)、URLは[URL の解析と構築](#url-の解析と構築)と読み合わせる。

| 基本操作 | 役割と返値 | 効果 |
| --- | --- | --- |
| `Http.client` | 互換入口として `ClientConfig` から `Client` を生成する | `@pure` |
| `Http.try_client` | `ClientConfig` を検証して `Result<Client, HttpError>` を返す | `@pure` |
| `Http.request` | `Client`と`Request`を借用し、`Result<Response, HttpError>`を返す | `effect {net}` |

以下は公開型と基本署名の宣言である。製品APIの同名操作との比較は本節末尾を参照する。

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

type Client

fn Http.client(config: ClientConfig) -> Client                       // `@pure`
fn Http.try_client(config: ClientConfig) -> Result<Client, HttpError> // `@pure`
fn Http.request(client: Client, request: Request) -> Result<Response, HttpError> // `effect {net}`
```

**型と構築条件。** 次の4つのrecordは読み取り専用であり、フィールド再代入を認めない。利用者が入力を構築する型と、操作結果から取得する型を分ける。

| 型 | 値の取得・構築 | 読み合わせること |
| --- | --- | --- |
| `ClientConfig` | 利用者がrecord literalで構築する | 入力recordの寿命と、client内のheader保持を区別する |
| `Request` | 利用者がrecord literalで構築する | `Url`・headers・bodyの所有と、request呼出し中の借用 |
| `Response` | 操作結果から取得する。raw record literalからの構築は認めない | 親`Result`と、保持したnested ownerの寿命 |
| `HttpError` | 失敗結果から取得する。raw record literalからの構築は認めない | `status`・`cause`を含む全フィールドの所有 |

**基本の値。**

- `Request.body` は空バイト列を許容する。
- `Response.status` は `100..=599` を想定する。
- `Request.url` は `std.net.url` の `Url` 型を使う。

macOS arm64 の LLVM AOT では、`Text.utf8.encode("")` を格納した `Request` と公式の要求ビルダーで作った `Request` の両方で、長さ0の本文を送信できる。 公開のループバック対照

**Clientの所有と呼出し中の借用。**

- `Client` は実装表現を公開しない一意所有handleであり、暗黙cloneを禁止する。直接の再束縛は所有権をmoveし、移動元の再利用はfrontendの安定診断`ownership.unique.use_after_move`として拒否し、backend/runtimeへ到達させない。
- `Http.request` は`Client`と`Request`をcall中だけborrowし、requestの成否にかかわらず両者の所有権を消費しない。呼出後も同じ`Client`を利用でき、入力`Request`とその`Url`は呼出側のscopeで通常どおり解放する。handleはlexical scope終了時にversioned lifecycle ABIで閉じ、明示closeとdrop fallbackが重なっても実資源の解放は一度だけとする。

**結果と失敗。** 成功値と失敗値は、それぞれが保持するフィールドを再帰的に所有する。

- `Http.request`の返却値はowned `Result`である。成功時の`Response` recordは`body`、`headers`、`status`を再帰的に所有し、外側`Result`のcopyは`inc_ref`、各ownerのscope終了は`dec_ref`で閉じる。recordから保持したnested ownerは外側`Result`を先にdropしても有効であり、最後のownerがdropされた時点で一度だけ解放する。
- 失敗時の`HttpError` recordは`cause: Option<NetError>`を含む全fieldを再帰的に所有する。connection failureで`cause.url`を設定する場合、その`Url`は独立したforeign ownerとしてURL registry entryを保持し、`HttpError`の最終dropから再帰的に解放する。元の`Request.url`のownerとは独立しており、一方のdropが他方を無効化してはならない。

**handleとconfigの検証。** client生成の返値、設定の検証時点、安定した診断キーを分けて確認する。

- close済み・異種・未登録handleによるrequestは`net.http.invalid_client`へ固定し、raw pointerをdereferenceしない。`ClientConfig.default_headers`はclient構築時に所有済み値へ写し、入力recordの寿命に依存させない。
- `Http.try_client` は `timeout_ms` が指定されていれば正であること、`max_redirects` が `0..=20` に収まること、既定ヘッダー名が空でないASCIIトークンで値にCR/LFがないことを生成時に検証する。不正な設定は `ProtocolViolation` と `net.http.invalid_client_config` を返す。
- 互換入口 `Http.client` は不正な設定のある `Client` も返す。その場合は `Http.request` が通信を始める前に `net.http.invalid_client_config` を返す。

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
| `Unknown` | 進行状況を返さない提供元の失敗など、試行がどこまで進んだかを確認できない。 |

`Content-Length` の長さに達する前に本文が途切れた場合や、chunked応答の終端がない場合は、`net.http.incomplete_response` と `ResponseStarted` を返す。途中の本文は成功値として公開しない。例えば201のステータスと `Location` が分かっていれば、呼出し側は作成した資源を照会できる。再送の判断には、進行状況、操作の冪等性、本文の再現可否、呼出し側の方針を合わせて使う。 [N91の採用仕様](decisions/rationale.md#n91-通信エラーと要求を再送できる条件) [HTTP/1.1のメッセージ長](https://www.rfc-editor.org/rfc/rfc9112.html#section-6.3)

**基本APIと製品仕様。** 以下の基本契約と互換方針を保持し、具体的なpackage APIは[`official.net`](../../plugins/net/reference.md)と読み合わせる。

- request / response、header、status、client 基本契約の細部は `std.net.http` を正本として読む。
- 基本のHTTP通信は `std.net.http` が提供する。送信オプションや応答の読み取り制御が必要な場合は、依存関係に `reml-official-net` を追加して `official.net` を明示的にimportする。公開入口にはそれぞれ別のAPI IDを割り当てる。
- `reml-official-net`の配布artifactとtarget側frontend / execution projectionが存在しない段階では、既存`std.net.http`面をboundary-compatibility実体として維持し、core compilerへ`official.net`をbuiltin注入しない。source削除にはtargetの先行提供、利用観測、deprecation、exact fix-it、移行期間、明示的なremoval authorizationを要する。
- このproduct境界は`Client`の一意所有lifecycle、capability検査、`Http.request`のborrow / owned-result契約、stable diagnosticを変更しない。target package実装時も同じ契約を継承しなければならない。

**同名操作の比較。** 別API IDを持つ操作は、名前だけで引数・返値・所有権まで同じとは判断しない。

| 基本/互換面 | 本節の基本署名 | 製品仕様で比較する操作 |
| --- | --- | --- |
| `std.net.http.client` | `ClientConfig`を受けて`Client`を返す | `official.net.http.client`は`ClientOptions`を受けて`Result<Client, HttpError>`を返す |
| `std.net.http.try_client` | `ClientConfig`の検証結果を`Result<Client, HttpError>`で返す | `official.net.http.client`は同じ時点で検証し、公式の診断キーを返す |
| `std.net.http.request` | `Client`と`Request`を借用し、`Result<Response, HttpError>`を返す | `official.net.http.request`はmethodとURLから`Request`を構築する。送信は`official.net.http.send`を参照する |

標準と公式の送信入口はいずれも `Client` と `Request` を呼出し中だけ借用する。標準コードで生成時に設定を検証するには `Http.try_client` の `Err` を処理する。公式HTTPへ移行する場合は `official.net.http.client` の `Err` を処理し、`official.net.http.request` で要求を構築して `official.net.http.send(client, request, options)` で送る。本文の上限や取消しは `RequestOptions` に指定する。 [公式HTTPの移行例](../../plugins/net/reference.md#41-標準httpからの移行)

**タスクの取消し。** 実行中のタスクが取り消されると、標準と公式のHTTP送信は、接続・送信・受信のどの待機からも `HttpErrorKind.Timeout` と診断キー `official.net.http.cancelled` を持つ `Err` で戻る。`std.net.http.request` には取消しの引数がないが、同じように戻る。`Tcp.connect`、`Tcp.accept`、`Tcp.read`、`Tcp.write`、`Udp.send_to`、`Udp.recv_from` は `NetErrorKind.Timeout` と `net.cancelled` を返す。`profile.net` の通信は `Cancellation` の取消しと同じエラーを返す。 [通信の待機を取り消す例](../../../tools/reml/tests/fixtures/task_spawn/cancel_network.reml)

元の互換方針と具体的な署名の適合、config検証・timeout/redirect、capability、成功/失敗のownerとengine / targetの対応は実行台帳のF367で照合する。adapterの意味を新たに選んだり、限定的なHTTP/TLS証拠を全transportの保証へ広げたりしない。

## 7. `std.net.socket`: TCP

本節は基本/互換面のTCP操作を定める。§7.1ではprofileへの製品境界、§7.2では明示importするlocal/TCP契約を読む。効果・capabilityは[§4](#4-効果タグと-capability)、数値アドレスと互換型の違いは[アドレスと名前解決](#アドレスと名前解決)を参照する。

| 基本操作 | 役割 | 所有権・結果の入口 |
| --- | --- | --- |
| `Tcp.connect` | URLへ接続する | 借用した`Url`から、streamを所有する`Result`を得る |
| `Tcp.listen` | URLで待ち受ける | 借用した`Url`から、listenerを所有する`Result`を得る |
| `Tcp.accept` | 接続を受け付ける | listenerを借用し、streamと`SocketAddr`を所有する`Result`を得る |
| `Tcp.read` | 最大件数を指定して読む | streamを借用する。partial readとEOFを区別する |
| `Tcp.write` | バイト列を書く | streamと入力`bytes`を借用し、partial writeを許容する |
| `Tcp.shutdown` | transportのread/write側を終了する | handleを借用する。資源を解放するcloseとは区別する |
| `Tcp.close` | stream payloadを閉じる | 外側ownerは消費しない。二重closeは失敗する |
| `TcpListener.close` | listener payloadを閉じる | 外側ownerは消費しない。二重closeは失敗する |

以下は公開型と署名の宣言断片である。本文で規定済みのlistener closeも、8面の一つとして列挙する。

```reml
type TcpStream
type TcpListener

enum ShutdownMode = Read | Write | Both

type SocketAddr = {
  host: string,
  port: int,
}

fn Tcp.connect(url: Url) -> Result<TcpStream, NetError>                       // `effect {net}`
fn Tcp.listen(url: Url) -> Result<TcpListener, NetError>                      // `effect {net}`
fn Tcp.accept(listener: TcpListener) -> Result<(TcpStream, SocketAddr), NetError> // `effect {net}`
fn Tcp.read(stream: TcpStream, max_bytes: int) -> Result<bytes, NetError>          // `effect {net}`
fn Tcp.write(stream: TcpStream, bytes: bytes) -> Result<int, NetError>             // `effect {net}`
fn Tcp.shutdown(stream: TcpStream, mode: ShutdownMode) -> Result<(), NetError>     // `effect {net}`
fn Tcp.close(stream: TcpStream) -> Result<(), NetError>                       // `effect {net}`
fn TcpListener.close(listener: TcpListener) -> Result<(), NetError>          // `effect {net}`
```

**読み書きとtransport終了。**

- `TcpStream` は `std.io.stream` 相当の読み書き契約を持つ。`Tcp.read` / `Tcp.write` はその公開facadeであり、partial read / partial writeを許容する。
- `Tcp.read`の空`bytes`はEOFを表す。`max_bytes`は正数でなければならない。
- `Tcp.shutdown`では `ShutdownMode.Read`、`ShutdownMode.Write`、`ShutdownMode.Both` で終了する方向を指定する。資源の解放には `Tcp.close` を使う。

**streamの所有と解放。**

- `Tcp.connect`は入力`Url`をcall中だけ借用し、実OS streamを保持するforeign-owner `TcpStream`をowned `Result`で返す。`TcpStream`のcopyはownerを共有し、明示`close`がない場合も最後のownerのdropでstreamを閉じる。
- `Tcp.read` / `Tcp.write` / `Tcp.shutdown` / `Tcp.close`は`TcpStream`をcall中だけ借用する。`Tcp.write`は入力`bytes`も借用し、いずれも呼出し元のownerを消費しない。
- `Tcp.read`の成功`bytes`、`Tcp.write`の成功`int`、`Tcp.shutdown` / `Tcp.close`の成功`Unit`、全失敗`NetError`は、それぞれ独立して解放可能なowned `Result`である。
- `Tcp.close`はstream payloadだけを一度閉じ、外側ownerは消費しない。2回目のcloseはowned `Err`を返し、close後のowner dropはOS streamを二重解放しない。

**listenerとaccept結果の所有。**

- `Tcp.listen`は入力`Url`をcall中だけ借用し、実OS listenerを保持するforeign-owner `TcpListener`をowned `Result`で返す。`TcpListener`のcopyはownerを共有し、明示`TcpListener.close`がない場合も最後のownerのdropでlistenerを閉じる。
- `Tcp.accept` / `TcpListener.close`は`TcpListener`をcall中だけ借用し、呼出し元のownerを消費しない。`Tcp.accept`の成功値はaccepted `TcpStream`と`SocketAddr`を再帰的に所有する独立したowned `Result`であり、外側`Result`をdropした後も明示的に複製した各field ownerは有効である。
- `TcpListener.close`はlistener payloadだけを一度閉じ、外側ownerは消費しない。2回目のcloseはowned `Err`を返し、close後のowner dropはOS listenerを二重解放しない。

**関連契約。** 基本の読み書きと資源の寿命は[`std.io`](../io/reference.md)も読み合わせる。

- socket addressとstream optionの詳細は `std.net.socket` の詳細契約へ送る。

基本/互換面とprofile面の型・署名、capability、alias/close後の状態、失敗時の解放と実行環境の対応は、末尾のF368で照合する。

### 7.1 `profile.net.tcp` への製品境界

基本/互換の8操作と、別IDを持つプロファイルの対応を示す。

| 比較すること | 基本/互換面 | profile面で確認する条件 |
| --- | --- | --- |
| 待受けの公開名 | `listen` | `bind`への改名と明示`ListenOptions` |
| 接続先の型 | `Url`と、結果の`SocketAddr` | 数値`SocketAddress`への入力・結果の対応 |
| close | stream用とlistener用の2入口を借用して呼ぶ | sealed `SocketResource` 制約の1入口で共有資源を借用して閉じる |
| 操作の引数・効果 | 基本署名と`net` | options/cancellation、mutable borrow、`io.async`等を個別署名で確認する |
| 利用と提供 | 既存sourceのABI・公開契約 | 明示profile artifactとfrontend/execution projection、個別targetの証拠 |

元の互換方針は次の5項を保持する。

- `std.net.socket.tcp`の`accept` / `close` / `connect` / `listen` / `listener.close` / `read` / `shutdown` / `write`は、別API IDの`profile.net.tcp` 7面へ向かう互換forwarderである。これは単純なnamespace移動ではなく、`listen`から`bind`への改名、`Url`から`SocketAddress`への入力変更、options / cancellation / `io.async`効果の追加を伴う。
- stream用`Tcp.close`とlistener用`TcpListener.close`は、`SocketResource`制約を持つ単一の`profile.net.tcp.close<T>`へ合流する。adapterはresource種別を推測してはならず、型制約とprofile contractに従ってdispatchする。
- `profile.net.tcp`はruntime-profile catalogが所有する明示import面であり、core compilerのbuiltin `std.*`やpreludeへ注入しない。target 7面にphysical contract、frontend projection、execution routeがない間は`multi-layer-gap`として扱う。
- 現行source 8面のdirect-native ABI、foreign-owner `TcpStream` / `TcpListener`、owned `Result` graph、partial I/O、EOF、shutdownとcloseの区別、double-close fail-closed意味論を互換面として維持する。source providerの存在をprofile target実装済みの証拠へ読み替えない。
- source削除は未承認である。targetの先行公開、利用観測、deprecation、正確なfix-it、移行期間、削除認可が揃うまで8面を保持する。

「projection等がない間はmulti-layer-gap」という条件付き方針と、現在の登録・当時の限定実証は分けて確認する。source providerの存在だけでも、古い未提供時点の記録だけでも、現在の全targetの状態を決めない。型・所有権・効果を含むadapterの適合はF368で照合する。

標準TCPから移行する際は、URLから数値の接続先を取り出す処理と、接続と書き込みの取消しを明示する。次の例は1回の書き込みで受理したバイト数を返す。

```reml
use package(NetProfile).profile.net.tcp as Tcp

fn write_once(peer: SocketAddress, options: ConnectOptions, bytes: bytes) -> Result<uint, NetError> {
  var stream = try Tcp.connect(peer, options)
  let written = try Tcp.write(stream, bytes, options.cancellation)
  let _ = try Tcp.close(stream)
  Ok(written)
}
```

### 7.2 `profile.net.local` / `profile.net.tcp` 正準契約

`profile.net`はruntime-profile packageを明示importした場合だけ利用できる。`std.*` builtinまたはpreludeへ自動注入しない。既定値は呼出側が明示的に構築し、profile ABI境界で省略引数を推測しない。

以下はローカルソケットとTCPの公開宣言である。TCP `write` の契約は本節の後半に示す。

```reml
type LocalSocketName = { value: string }
type LocalListener
type LocalStream
type ListenOptions = { backlog: int, reuse_address: bool }
type ConnectOptions = { deadline: Option<Deadline>, cancellation: Cancellation }
sealed trait SocketResource
enum ShutdownDirection = Read | Write | Both

fn profile.net.local.bind(name: LocalSocketName) -> Result<LocalListener, NetError> !{net}
fn profile.net.local.connect(name: LocalSocketName, deadline: Option<Deadline>) -> Result<LocalStream, NetError> !{net, io.async}
fn profile.net.tcp.accept(listener: &write TcpListener, cancellation: Cancellation) -> Result<(TcpStream, SocketAddress), NetError> !{net, io.async}
fn profile.net.tcp.bind(address: SocketAddress, options: ListenOptions) -> Result<TcpListener, NetError> !{net}
fn profile.net.tcp.close<T: SocketResource>(resource: &T) -> Result<(), NetError> !{net}
fn profile.net.tcp.connect(address: SocketAddress, options: ConnectOptions) -> Result<TcpStream, NetError> !{net, io.async}
fn profile.net.tcp.local_address(listener: &TcpListener) -> Result<SocketAddress, NetError> !{net}
fn profile.net.tcp.read(stream: &write TcpStream, max_bytes: USize, cancellation: Cancellation) -> Result<bytes, NetError> !{net, io.async}
fn profile.net.tcp.shutdown(stream: &write TcpStream, direction: ShutdownDirection) -> Result<(), NetError> !{net}
```

**入力recordと明示引数。** `LocalSocketName`、`ListenOptions`、`ConnectOptions`は、利用者が構築できる読み取り専用recordであり、フィールド再代入を認めない。

| 入力record | 利用先 | 明示する内容 |
| --- | --- | --- |
| `LocalSocketName` | local bind/connect | providerが解釈する`value`と、空文字/NUL/target上限の条件 |
| `ListenOptions` | TCP bind | `backlog`と`reuse_address` |
| `ConnectOptions` | TCP connect | `deadline`と`cancellation` |

- `LocalSocketName`は利用者構築可能なreadonly recordであり、`value`は空文字、NUL、target上限超過を拒否する。OS namespaceへの解釈はprofile providerが所有し、別targetの規則へ外挿しない。
- `ListenOptions.backlog`は`1..=4096`、`reuse_address`は明示値とする。`ConnectOptions`はdeadlineとcancellationを一つのbounded入力へ束ねる。入力recordはすべてcall中だけborrowする。

`bind` にポート `0` の `SocketAddress` を渡すと、OSが待ち受けポートを割り当てる。同じリスナーを `local_address` に借用して実際の数値アドレスを取得できる。取得したアドレスはリスナーを閉じた後も読める。閉じたリスナーの照会は `profile.net.socket.closed` を返す。`connect` は宛先のポート `0` を `profile.net.tcp.invalid_destination_port` で拒否し、接続を始めない。

**共有ownerとclose/shutdown。** 基本面とプロファイルの `close` は共有ハンドルを借用する。

- `LocalListener` / `LocalStream` / `TcpListener` / `TcpStream`はcopyでownerを共有するforeign-owner handleである。成功`Result`はhandleまたは値graphを所有し、失敗`NetError`も入力から独立したowned graphとする。
- `SocketResource` はプロファイルが定義する sealed trait で、`TcpStream` と `TcpListener` が実装する。`close` は共有資源を一度だけ閉じる。
- `ShutdownDirection`は`Read` / `Write` / `Both`のclosed enumで、compat adapterだけが`std.net.ShutdownMode`へ写像する。`shutdown`はhandleをborrowし、`close`とは区別する。

**read/writeと取消し・期限。** 結果の公開前の検査と、既に行われたI/Oの状態を区別する。

- `read`は`max_bytes`を`1..=16 MiB`へ制限し、空`bytes`をEOFとする。accept/connect/readは公開前とblocking境界後にcancellation/deadlineを確認し、cancel後の新規handleを公開しない。

**後続の既決追加: TCP write。** `profile.net.tcp.write`はstreamをmutable borrowし、入力`bytes`とcancellationを呼出し中だけ借用する。入力は0〜16 MiB（両端を含む）を許し、成功時もshort writeを返してよい。成功・失敗・取消しのいずれでも呼出し側の入力ownerを消費しない。`net`と`io.async`の効果を持つ。

**読取り長の型と範囲。** `read` の `USize` は採用決定とprovider ABIの `usize` に対応し、ソース型検査では `uint` と同じ型として扱う。`int` の変数と負のリテラルは型検査で拒否する。符号なしで表せる0と16 MiB超も、providerが `profile.net.tcp.invalid_read_limit` で拒否する。追加 `write` の完全署名との対応はF368で追跡する。 [採用決定の署名](decisions/p50-network-runtime-profile-multi-layer-gap-001-architecture-decision.json) 公開とproviderの対照

**providerと実証範囲。**

- TCP接続の正準ABIは `reml_profile_net_tcp_connect_v2` とする。処理系は起動時の権限を識別する値を内部引数として渡す。旧 `reml_profile_net_tcp_connect_v1` を呼ぶ成果物は権限を判定できないため接続を開始せず、再ビルドを案内する。TCP終了の正準ABIは借用を受け取る `reml_profile_net_tcp_close_v2` とする。既存成果物には所有引数を受け取る終了ABIがある。
- `TcpStream` と `TcpListener` はコピー間で同じソケットを共有する。最初の `close` は待機中の読み書きや `accept` を終了させる。既に受け付けた接続はその接続の所有値で使い続けられる。閉じた共有資源への後続操作と二度目の `close` は `profile.net.socket.closed` を返す。相手側が送信を終了した場合に受信する空の `bytes` は成功である。
- C2の最初の実行対象はmacOS arm64 nativeとする。Linux/Windows、Wasm full profile、JIT、interpreterは実証まで`not-audited`または`unsupported`を維持し、local socketをWindows named pipeへ暗黙変換しない。

基本/製品の署名と数値型、sealed制約/descriptor、peerの型、取消し・期限と失敗/owner、capabilityとtargetの対応は実行台帳のF368で照合する。既決の条件と、選定sourceや過去の限定実証が示す範囲を分けて確認する。

## 8. `std.net.socket`: UDP

UDPの基本面では、socketの作成、datagramの送信・受信、明示closeを扱う。受信結果の`Datagram`は、受信した`bytes`と送信元`peer`をまとめた値である。まず本節の型と所有権を読み、profileへの引数・型・効果の変更は[§8.1](#81-profilenetudp-への製品境界)で確認する。

| 基本操作 | 入力の扱い | 成功結果・終了の扱い |
| --- | --- | --- |
| `Udp.bind` | `Url`を呼出し中だけ借用する | 共有ownerを持つ`UdpSocket`を返す |
| `Udp.send_to` | socket・bytes・peerを呼出し中だけ借用する | 入力から独立した送信量の`Result<int, NetError>`を返す |
| `Udp.recv_from` | socketを呼出し中だけ借用する | `bytes`と`peer`を所有する`Datagram`を返す |
| `Udp.close` | 外側のsocket ownerを消費しない | OS socketを閉じる。再closeと後続dropは下記の規則に従う |

```reml
type UdpSocket

type Datagram = {
  bytes: bytes,
  peer: SocketAddr,
}

fn Udp.bind(url: Url) -> Result<UdpSocket, NetError>                                // `effect {net}`
fn Udp.send_to(socket: UdpSocket, bytes: bytes, peer: SocketAddr) -> Result<int, NetError> // `effect {net}`
fn Udp.recv_from(socket: UdpSocket) -> Result<Datagram, NetError>                   // `effect {net}`
fn Udp.close(socket: UdpSocket) -> Result<(), NetError>                             // `effect {net}`
```

**型と詳細契約。** 基本面の`Datagram.peer`は`SocketAddr`であり、profile側の`SocketAddress`と区別する。`Datagram`は操作が生成する読み取り専用recordである。フィールドの投影はできるが、raw record literalによる構築やフィールド再代入は認めない。

- datagram 契約、peer address、buffer policy、socket option の詳細は `std.net.socket` を参照する。

**共有socketと送受信結果。** socket自体のownerと、返却値・その内部値のownerを分けて読む。

- `Udp.bind`は`Url`をcall中だけborrowし、成功時はforeign-owner `UdpSocket`を含むowned `Result`を返す。`UdpSocket`のcopyは`inc_ref`、各ownerのscope終了は`dec_ref`とし、最後のownerがdropされた時点で未closeのOS socketを一度だけ閉じる。
- `Udp.send_to`は`UdpSocket`、`bytes`、`SocketAddr`をcall中だけborrowする。成功・失敗のどちらでも入力ownerを消費せず、返却する`Result<int, NetError>`は入力から独立して所有される。
- `Udp.recv_from`は`UdpSocket`をcall中だけborrowし、成功時のowned `Datagram` recordが`bytes`と`peer`を再帰所有する。nested valueを別ownerとして保持した場合、外側`Result`の先行drop後も有効でなければならない。

**明示closeと失敗後の解放。** OS socketの終了と、外側のReml ownerの解放は別の操作である。

- `Udp.close`はOS socketを明示的に閉じるが外側のReml ownerは消費しない。2回目以降は`net.address.invalid`のowned `Err`を返し、後続のowner dropはno-op相当でdouble freeしない。bind/send/recv/closeの全失敗値はowned `NetError` graphとして最終dropで再帰解放する。

### 8.1 `profile.net.udp` への製品境界

プロファイルでUDPを使う場合は、依存に `reml-profile-net` を加え、`profile.net.udp` を明示的にimportする。UDPの終了には `profile.net.udp.close` を使う。

| 基本面 | 製品面（別API ID） | 読み替えずに確認する差分 |
| --- | --- | --- |
| `std.net.socket.udp.bind` | `profile.net.udp.bind` | `Url`から`SocketAddress`へ変更し、`UdpOptions`を明示する |
| `std.net.socket.udp.recv_from` | `profile.net.udp.receive_from` | 受信上限、期限、取消しを明示する。効果は `net` と `io.async` |
| `std.net.socket.udp.send_to` | `profile.net.udp.send_to` | 数値の送信先、期限、取消しを明示する。効果は `net` と `io.async` |
| `std.net.socket.udp.close` | `profile.net.udp.close` | ソケットを借用して共有資源を閉じる。効果は `net` |

**移行条件と既存source。** 以下の4項を、APIの対応、artifact境界、既存sourceの保証、削除条件の順で読む。

- 両方の名前空間の入口には別のAPI IDを割り当てる。移行時には接続先の型、上限、取消し、期限、失敗を報告する時点、効果と権限を照合する。
- `profile.net.udp` はruntime-profile catalogが提供する。利用する環境ごとに公開面と提供元を照合する。
- 基本面では4操作のABIと共有所有の契約を保持する。プロファイルの `close` では終了済みを専用の診断キーで返す。
- 基本面を廃止するには移行先の公開、利用状況の確認、廃止予定と正確な移行方法の案内、移行期間、廃止の認可を要する。

UDPのプロファイル操作は引数を明示する。 [送受信とバインドの上限](decisions/p50-network-runtime-profile-multi-layer-gap-002-architecture-decision.md)

| profile操作 | 明示する入力 | 境界条件・効果 |
| --- | --- | --- |
| `bind` | `SocketAddress`と`UdpOptions` | ポート`0`ではOSが割り当てる。`reuse_address`・`broadcast`を明示する。効果は`net` |
| `local_address` | `&UdpSocket` | `Result<SocketAddress, NetError>` を返す。効果は `net` |
| `receive_from` | `UdpSocket`、limit、`Option<Deadline>`、`Cancellation` | limitは1〜65,507 bytes（両端を含む）。効果は`net`・`io.async` |
| `send_to` | `UdpSocket`、`bytes`、peerの`SocketAddress`、`Option<Deadline>`、`Cancellation` | payloadは0〜65,507 bytes（両端を含む）。効果は`net`・`io.async` |
| `close` | `&UdpSocket` | 待機中の操作を終了し、OS資源を一度だけ解放する。効果は `net` |

`UdpOptions`は利用者が構築できる読み取り専用record `{ reuse_address: bool, broadcast: bool }`である。profile側の`Datagram`は操作が生成する読み取り専用recordで、`bytes: bytes`と`peer: SocketAddress`を所有する。基本面の`Datagram`とは別の型identityであり、暗黙再利用しない。

`local_address` は開いているソケットのアドレスを返す。閉じたソケットでは `profile.net.socket.closed` を返す。`send_to` は宛先のポート `0` を `profile.net.udp.invalid_destination_port` で拒否し、OSにデータグラムを渡さない。

送受信は入力を呼出し中だけ借用し、結果を独立して所有する。取消しや期限が先に確定すると、受信キューや送信先に手を加えず、その後も同じソケットを使える。OSが先に送受信を確定した場合はその結果を返す。診断キーは終了済みが `profile.net.socket.closed`、取消しが `profile.net.cancelled`、期限切れが `profile.net.deadline_expired` である。明示終了を省いた場合は、最後の所有値の破棄でOS資源を解放する。

送信先と期限を明示して送信し、成功後にソケットを閉じる移行例を示す。この例では依存の別名を `NetProfile` とする。

```reml
use package(NetProfile).profile.net.udp as Udp

fn send_packet(address: SocketAddress, peer: SocketAddress, bytes: bytes, deadline: Option<Deadline>, cancellation: Cancellation) -> Result<uint, NetError> {
  let options: UdpOptions = {reuse_address: false, broadcast: false}
  var socket = try Udp.bind(address, options)
  let sent = try Udp.send_to(socket, bytes, peer, deadline, cancellation)
  let _ = try Udp.close(socket)
  Ok(sent)
}
```

従来の `udp://0.0.0.0:0/` から自動割り当てを使う待ち受けへ移行する場合は、`listen_address` の設定を `"0.0.0.0:0"` に変更する。`std.net.addr.parse_socket` で解析したアドレスを `Udp.bind` に渡す。同じソケットを開いたまま `Udp.local_address` を呼び、返された `port` を通知に使う。ワイルドカードで待ち受ける場合、接続先として通知するホストには到達可能なインターフェースのアドレスを使う。以前にビルドしたネイティブ成果物のために、従来のUDP URLを受理する旧ABIも提供する。 [公開移行例](../../../tools/reml/tests/fixtures/reliability/io/socket_auto_port.reml)

**受信上限と送信量の型。** カタログは `USize`、ネイティブABIは `usize` を使う。macOS arm64では現行の型検査が例の `uint` を受け付ける。基本面では `int` を使う。受信上限を超えるデータグラムとsocket optionのOSごとの挙動は引き続き照合する。 実行台帳のF369

**提供段階と実証範囲。** 対応状況は実行方式と対象環境ごとに確認する。保存したmacOS arm64のプロファイルUDPループバックは、その環境のLLVM AOTでの結果である。

## 9. `NetError`

ネットワーク操作が返す失敗値と、それを診断・監査へ渡す契約を分けて読む。

| 対象 | 本章で確認すること | 関連する正本 |
| --- | --- | --- |
| `NetError` | TCP / UDP / HTTP下位失敗の値・分類・所有権 | 本節と各操作の失敗条件 |
| `Diagnostic` | 診断への射影、`Net` domain、表示・発行の責務 | [std.errors](../errors/reference.md)、[std.system](../system/reference.md) |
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
  | CapabilityDenied(CapabilityCheckError)
```

**失敗値の読み方。**

| フィールド | 型 | 役割 |
| --- | --- | --- |
| `kind` | `NetErrorKind` | 操作の失敗を表す。権限判定の失敗は `CapabilityDenied` に型付きの理由を保持する |
| `message` | `string` | 失敗の説明を保持する |
| `diagnostic_key` | `string` | 診断キーを保持し、診断への射影時に対応を確認する |
| `retryable` | `bool` | 呼出し側がretry policyを判断する材料とする |
| `url` | `Option<Url>` | 失敗に付随するURLがある場合に保持する |

`NetError`はネットワーク操作が生成する読み取り専用recordである。フィールドを投影できるが、raw record literalによる構築や再代入は認めない。owned recordは文字列と内部の`Url` ownerを再帰所有する。

`NetErrorKind` は上記の閉じた和型です。従来の9分類はそれぞれのタグを保持し、N98の `CapabilityDenied` が権限判定の詳細を運びます。旧綴りの経緯と現行catalog・frontendでの受理範囲は、P13とP20bの記録を参照します。 [P13の決定](decisions/p13-011-net-reopen-judgment.md)

**適用範囲と呼出し側の責務。**

- `NetError` は TCP / UDP / HTTP 下位失敗の共通基底として扱う。
- `retryable` は呼び出し側の retry policy 判定に使う。
- diagnostics への射影は `std.errors.diagnostic` / `std.system.diagnostics` を参照し、本章に report transport を持ち込まない。

`retryable`を使った具体的な再試行手順は呼出し側のpolicyであり、本節は自動再試行を定めない。分類・キー・URLの診断射影、旧綴りとABIの整合は実行台帳のF370で追跡する。

## 10. 監査ログと診断キー

ここでは、ネットワーク操作の監査語彙と最小metadataを定める。失敗値の返却、`Diagnostic`への射影、監査イベントの記録、report transportの実行はそれぞれの責務として確認する。

**最小語彙と初期イベント。**

- `Diagnostic.domain = Net` を既定とし、`std.system.audit` の metadata には `net.url`, `net.method`, `net.status`, `net.request_bytes`, `net.response_bytes`, `net.elapsed_ms`, `net.peer`, `net.listen_port` の該当項目を残す。
- `event.kind` は `net.http.start`, `net.http.request`, `net.http.response`, `net.http.finish`, `net.tcp.connect`, `net.tcp.listen`, `net.udp.bind`, `net.udp.send` を初期イベント集合とする。

| metadataのまとまり | 該当するキー |
| --- | --- |
| URL・HTTPの操作と結果 | `net.url`, `net.method`, `net.status` |
| 送受信量 | `net.request_bytes`, `net.response_bytes` |
| 経過時間 | `net.elapsed_ms` |
| 通信相手・待受けport | `net.peer`, `net.listen_port` |

「該当項目」と、各イベントで必須となるキー集合を区別する。8キーすべてを全イベントへ一律に要求したとは読まない。初期イベント集合の列挙も、全provider・全engineでの発火実証を意味しない。

**標準・公式HTTPの呼び出しと試行。** 呼び出しごとに一つの UUID を発行し、その呼び出しの `AuditEnvelope.audit_id` に設定する。同じURLに対する並行呼び出しにもそれぞれ別のIDを割り当てる。

| イベント | 記録の時点 | `net.attempt` |
| --- | --- | --- |
| `net.http.start` | HTTP呼び出しの開始 | `null` |
| `net.http.request` | 一試行で要求の書き込みを完了 | 1から始め、同一呼び出し内で試行ごとに加算する |
| `net.http.response` | 一試行で応答の読み取りを完了 | 対応する試行番号 |
| `net.http.finish` | 呼び出しが終了した時点に一件 | 最後の試行番号、試行前に終了した場合は `null` |

4イベントは `net.url`、`net.method`、`net.status`、`net.request_bytes`、`net.response_bytes`、`net.elapsed_ms`、`net.attempt` を持つ。終了イベントには `net.outcome` と `error.code` も付ける。終了時のステータスと本文バイト数は最後の試行で取得した値とする。要求の本文バイト数はソケットへ書き込んだ分、応答の本文バイト数は読み取ってフレーミングを除いた分を数える。本文の取得が途中で止まっても、判明したステータスと取得済みバイト数を記録する。不明な値は `null`、実測がゼロの場合は `0` を記録する。

`net.outcome` は応答受信完了 `response_complete`、通信失敗 `transport_error`、期限切れ `timed_out`、利用者による取消し `cancelled`、試行前の入力や権限の拒否 `rejected` のいずれかとする。全本文を受け取った後に公式APIの本文制限やJSON変換で失敗した場合は `response_complete` と該当の `error.code` を併記する。呼び出しの通信結果は終了イベントから集計する。 [採用仕様 N92](decisions/rationale.md#n92-ネットワーク監査の相関と終了結果の集計) [監査集計の手順](../../../docs/guides/tooling/audit-metrics.md#httpの終了結果の集計)

**ネイティブの `profile.net.tcp.connect`。** 提供元では、`net.tcp.connect` の登録、現在の実行への付与、Stable以上のStage、`net` の許可範囲と提供状態を接続直前に照合する。[`std.system.runtime.check_capability`](../system/reference.md#22-stdsystemruntime-stage-と-capability-検証) と同じ判定を使い、拒否は `NetErrorKind.CapabilityDenied(CapabilityCheckError)` を持つ `NetError` として返す。照会後に登録が変わった場合や、照会を省略して接続した場合にも、操作を開始する時点の条件を使う。権限を確認した後にOSが接続を拒否した場合は `NetErrorKind.ConnectionRefused` を返す。関数自体に `@requires_capability` がある場合は、関数に入る前の権限照合も行う。

`REML_EFFECT_LOG_PATH` で効果ログを指定すると、`capability_check` と `net.tcp.connect` を共通の `capability.id` で追える。関数に入る前の判定は `capability.source = "native-launch"`、接続開始時の判定は `capability.source = "native-operation"` とし、要求Stageと取得できたStageを記録する。提供元から返す接続結果の `net.outcome` は `success` または `error` とし、失敗時は返した診断キーを `error.code` に記録する。入力が数値ソケットアドレスのため `net.url` は `null` とし、権限を確認して接続先を得られた場合は `net.peer` に記録する。

**キーの欠落と運用。**

- 必須メタデータが欠落した場合は `net.audit.missing_metadata` を `Warning` として記録する。
- `net.audit.missing_metadata` の検出手順、CI 判定、`null` と完全欠落の区別は `docs/guides/tooling/audit-metrics.md` を正本とする。

値を取得できない場合に`null`を保持したキーと、キー自体の完全欠落を区別する。値が`null`であることだけを理由に、キー欠落の`net.audit.missing_metadata`を追加しない。これは、`null`が業務上有効な値であることや、通信の成功を保証する規則ではない。検出・集計・CI判定は[監査metricsガイド](../../../docs/guides/tooling/audit-metrics.md#net-監査メタデータ欠落の運用)へ進む。

**照合中の実装境界。** 初期集合の`net.udp.bind`とruntimeの`net.udp.receive`、イベントごとの必須キー、`Diagnostic.domain = Net`と監査の`event.domain`、キー欠落warningと完成済み診断への射影は同一視しない。providerの発火箇所、通常イベントとwarningの順序、grant拒否・失敗時の記録、運用validatorの経路をF370で対応付ける。

大きい HTTP / UDP 使用例や timeout / retry を含む運用例は、本章の正本範囲に含めず `docs/guides/` と `examples/` 側で扱う。

### 10.1 `http` / `socket` / `naming` の境界

監査語彙の整合先と、運用の手順を定める先を次のように読む。

| 関心 | 語彙・契約の整合先 | 本章から進む先 |
| --- | --- | --- |
| HTTPの操作・応答 | `std.net.http` | [§6](#6-stdnethttp) |
| peer / port / listen / bind / connect | `std.net.socket` | [TCP §7](#7-stdnetsocket-tcp)、[UDP §8](#8-stdnetsocket-udp) |
| DNS / resolver / authority解決 | `std.net.naming` | 本章の[アドレスと名前解決](#アドレスと名前解決) |
| transport / retry / timeout / queueの運用 | `std.concurrency.*` | [std.concurrency](../concurrency/reference.md) |

- HTTP level の監査語彙は `std.net.http` と整合する。
- peer / port / listen / bind / connect など socket level の語彙は `std.net.socket` と整合する。
- DNS / resolver / authority 解決に関する語彙は `std.net.naming` と整合する。
- transport、retry、timeout、queue 運用そのものは `std.concurrency.*` を参照する。

同じ操作に関係する語彙でも、ネットワークの失敗分類、監査metadata、並行実行の運用手順を一つの契約へまとめない。規則・provider・targetごとの対応はF364・F370で追い、監査の記録だけを通信・権限検査・配送の証明にはしない。

## 11. 配置方針

`std.net` は利用者が直接参照する基本章として配置する。
理由は次の通りである。

- URL 解析や最小 HTTP client / TCP / UDP は、利用者が直接触れる基礎 API に近い。
- capability、監査、async 連携は `std.system.*` / `std.concurrency.*` と相互参照すれば十分であり、章自体を制度・高度系列へ移す必要はない。
- `std.io` / `std.path` と同じく、利用者向けの基本導線として置くほうが学習導線が自然である。

本章を基本章として読むときは、個別の契約と、他章へ進むための導線を次のように使い分ける。

| 読む目的 | 本章で確認すること | 詳細へ進む入口 |
| --- | --- | --- |
| ネットワーク操作を使う | URL・名前解決・HTTP・TCP / UDPの型、失敗、所有権 | [§2の読順](#2-本章の読み方)から個別節へ進む |
| 権限・監査・非同期運用を読み合わせる | ネットワーク側の条件と担当する正本 | [§1の責務分担](#1-位置付け)から参照先へ進む |
| 他の基本章と学ぶ | `std.io` / `std.path`との関係と章の配置 | [標準ライブラリoverview](../stdlib-overview.md)へ戻る |

これは章の配置と読順の説明であり、公開APIの移動・削除やtargetの対応状況を変えるものではない。基本面とpackage / profile、型・効果・所有権・失敗・監査の未解決な対応は実行台帳のF362〜F370で追跡する。章内の確認済み範囲と、意味・実装の残件を分けて再訪する。
