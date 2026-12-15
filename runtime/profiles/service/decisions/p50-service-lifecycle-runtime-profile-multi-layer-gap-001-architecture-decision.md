# P50 runtime-profile service architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

C1では8 APIを独立した`reml-profile-service@0.1.x`のcanonical surfaceとして採用した。ABI variantは`reml-profile-service-0.1-v1`であり、core std登録やambient fallbackを認めない。草案のlisten既定値はABI境界で推測せず、`ServerOptions`を明示引数にする。route handlerは純粋な`(Request) -> Result<Response, ServiceError>`、重複routeを表現するためroute自体も`Result<Router, ServiceError>`へ補正する。

profile固有型は`Server`、`Router`、`ServerOptions`、`Shutdown`、`ServeReport`、`ServiceErrorKind`、`ServiceError`の7型である。`Request`、`Response`、`SocketAddress`、`HttpMethod`、`JsonEncode`、`Bytes`は既存の正準identityを再利用する。Serverはlistenから得る一意resourceでcloseまたはserveがconsumeし、Routerはroute/serveがconsumeする。routeへ渡したhandler ownerは成功時だけRouterへ移り、失敗時は境界内で解放する。

providerは有限のconnection、header、body、timeout、route pattern、request上限を持つHTTP/1.1実装とする。method/pathはexact一致、bodyは一度だけ読め、暗黙truncateを禁止する。textは返却型にerror channelがないため不正statusを500へ正規化し、jsonはstatus・encoding・body上限をtyped errorで返す。

C2ではmacOS arm64を最初の実行対象として、解決済みartifactから8 API wrapperをLLVM AOTへ通し、9 versioned symbolの独立C consumer、exact POST loopback、body one-shot、hard limit、owner単一解放を実証した。Wasmは`profile.service.unsupported_target`でfail-closeし、Linux、Windows、JIT、MIR、interpreterは未監査のまま昇格しない。
