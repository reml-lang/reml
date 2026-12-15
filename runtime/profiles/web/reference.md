# Web ランタイムプロファイル

`profile.web` は、ネイティブの検証用提供元を通じて fetch、ストレージ、構造値の複製、URL の解決を提供する。ブラウザーでの実行は[ブラウザー配布の契約](../../../compiler/backend/wasm/reference.md#8-browser-deployment-profile)を参照する。

## パッケージと対象

`profile.web` は `profile.host` と独立したruntime profileである。frontendが公開面を導入するのは、依存解決済みartifactのpackage identityが `reml-profile-web` と一致した場合だけである。

両方の名前空間を使う場合は [`profile.host`](../host/reference.md) のパッケージも別に解決する。

依存を解決できない場合は、必要なパッケージ ID を `profile.artifact.required` で報告する。ブラウザー向けの Core Wasm や WASI でネイティブの検証用 API を参照すると、`profile.target.unsupported` が公開 API 名、対象、参照箇所を示す。

ABI variantは `reml-profile-web-0.1-v1`、providerの既定targetは `native` とする（[独立artifactの確定境界](decisions/p50-embedded-host-runtime-profile-multi-layer-gap-002-first-judgment.md)）。

## 公開型と操作

resourceの構築権限と、利用者が渡すrecordを区別する。

| 型 | 役割と構造 |
| --- | --- |
| `AbortController`、`WebResponse`、`WebStorage` | providerが所有・管理するopaque型 |
| `StructuredClone` | clone可能な構造値を、trait identityによって許可するmarker trait |
| `CloneLimits` | 有限値record。`max_depth: int`、`max_bytes: int`、`max_items: int` |
| `WebRequest` | `body: bytes`、`headers: Map<string, string>`、`method: string`、`url: Url` |
| `FetchOptions` | `body_limit: int`、`cancellation: Cancellation`、`deadline: Deadline` |
| `WebErrorKind` / `WebError` | kindは `Aborted`、`LimitExceeded`、`InvalidValue`、`BodyConsumed`、`ProviderFailure`、`CapabilityDenied`。`WebError` は `kind: WebErrorKind` と `message: string` を持つ |

公開関数の契約を、次の署名断片で示す。

各関数は `profile.web` に属する。現行フロントエンドは契約由来の既定引数を補完しない。`abort` の `reason`、`fetch` の `options`、`parse_url` の `base` は明示する。文字列型名は[値・式・型の正準名](../../../spec/README.ja.md#値式型)に従う。既存のカタログとフィクスチャに残る旧 `Text` の同期は課題 F160で追跡する。

```reml
fn abort(controller: AbortController, reason: string) -> () !{web}
fn body_stream(response: WebResponse) -> AsyncStream<bytes>
fn clone<T: StructuredClone>(value: T, limits: CloneLimits) -> Result<T, WebError>
fn fetch(request: WebRequest, options: FetchOptions) -> Result<WebResponse, WebError> !{web, async}
fn load<T: StructuredClone>(storage: WebStorage, key: string) -> Result<Option<T>, WebError> !{web}
fn parse_url(text: string, base: Option<Url>) -> Result<Url, UrlError>
fn storage(namespace: string) -> Result<WebStorage, WebError> !{web}
fn store<T: StructuredClone>(storage: WebStorage, key: string, value: T) -> Result<(), WebError> !{web}
```

## 中断と構造値の複製

`abort` はcontrollerを消費し、二重abortとstale handleを拒否する。

`clone` はtrait identityで許可された構造値だけを深く複製し、depth・byte・itemの各上限を処理前後で検査する。

未対応resource、closure、foreign owner、上限超過はtyped `WebError` とし、元値と部分生成値を漏らさない。

## Fetch とレスポンス

`fetch` は `body_limit`、`Cancellation`、`Deadline` を必ず検査し、決定的fixtureに登録されたrequestだけを処理する。実networkやambient browser fetchへfallbackしてはならない。

`fetch` は呼び出しのたびに、その実行に付与された Capability ID `web` を確認する。付与がない場合は `WebErrorKind.CapabilityDenied` を返し、エラーと監査記録に必要なIDを示す。CLIでは実行時に `--capability web` で付与する。現在のコンパイラは `reml_profile_web_fetch_v2` を使い、起動時に取り込んだ付与の識別子を提供元に渡す。

`body_stream` は、レスポンス本文の所有権を一度だけ既存の `AsyncStream<bytes>` ランタイムへ移す。

> **実装との照合。** 現行 Rust の入口は、リクエストとオプションの形、上限、取消し、期限を検査し、リクエスト本文を複製してレスポンスへ渡す。登録済みリクエストとの照合と登録外の拒否は引き続き確認する。 課題 F857

## ストレージ

`storage` は空namespaceを拒否し、providerが所有する `WebStorage` を返す。

handleには、namespace、key長、valueのbyte/item数、entry総数、総byte数の有限provider上限を適用する。

別providerのhandle、stale handle、上限超過は拒否する。

`store` は値をstructured cloneしてから原子的に置換し、失敗時には既存値を保持する。

`load` は保存値の独立したcloneを返し、呼出側で変更・dropしても保存値へ影響しない。

## URL の解決

`parse_url` は `std.net.Url` / `UrlError` carrierを再利用し、baseを指定した場合だけ相対参照を解決する（[web後続面の確定境界](decisions/p50-embedded-host-runtime-profile-multi-layer-gap-003-first-judgment.md)）。

> **実装との照合。** 現行のヘルパーは、クエリやフラグメントだけの参照、親パス、authority を含む相対参照で、[標準の `Url.resolve`](../../../libraries/std/net/reference.md)と異なる結果を返す。プロファイルの適用規則と共通実装への接続は引き続き確認する。 課題 F161

## 提供元と検証範囲

初期providerは決定的なin-process fixtureであり、ambient browser authorityやnetwork/storage authorityを取得しない。

対応区分はfrontend・direct runtime・LLVM AOTがsupport、JIT・MIR interpreter・Wasmが実行証拠追加まで `not-audited` である。

nativeの採取済み証拠はmacOS arm64のfixtureに対応し、他のOSや実browser実行へ外挿してはならない。

ネイティブの成果物と実行結果に記録する提供元の情報は[ホスト用プロファイルと共通](../host/reference.md#提供元と検証範囲)である。
