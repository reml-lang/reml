# libraries/plugins/net の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## D08・N89 HTTP の構築・送信および所有権

2026-12-03 JST 採用。設定だけで判定できる不正はクライアント生成時に検証し、`official.net.http.client` と、新設する `std.net.http.try_client` は `Result<Client, HttpError>` を返す。例えば負の `max_redirects` はこの時点でエラーにする。既存の `std.net.http.client` は互換入口とし、設定が不正なときは従来どおり最初の送信で通信開始前にエラーを返す。 2027-01-01 に、互換入口をなくして `std.net.http.client` が設定を検証する形にまとめた。 [標準の設定検証](../../../std/net/reference.md#6-stdnethttp) [公式の生成契約](../reference.md#3-http第1-slice-api) [reqwest のクライアント生成](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html#method.build)

公式の `request(method, url)` で要求を組み立て、`send` で通信を始める。空の本文や `Bytes` を持つ現在の `Request` は `send` が借用し、成功・失敗・取消しの後も呼び出し元が再利用できる。送信前の取消し後は、同じ要求を新しい送信オプションで使える。一度しか読めない送信用ストリームを将来提供する場合は、専用の型と所有権を受け取る送信操作で表す。要求の再利用と自動再送の可否は別の契約とし、自動再送は HTTP メソッドの性質や明示的な再試行方針に従う。 [現行の本文型](../reference.md#2-公開型と既存型の再利用) [現行の公式送信](../reference.md#4-http第2-slice-api) [Java の要求再利用](https://docs.oracle.com/en/java/javase/26/docs/api/java.net.http/java/net/http/HttpRequest.Builder.html#build()) [Go の本文再生成](https://pkg.go.dev/net/http#NewRequestWithContext) [HTTP の自動再試行](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)

反映時には、不正設定が `client`・`try_client` のどこで拒否されるかを、公式と標準の新旧入口で照合する。空の本文と `Bytes` について、同じ要求を連続して送信できることと、送信の失敗・取消しの後に再利用できることを確認する。送信前の取消しでは通信が始まらず、新しい送信オプションで同じ要求を送信できることを公開経路で確認する。移行例には、標準の `request` から公式の `request` と `send` に分ける手順と、クライアント生成時のエラー処理を示す。 既存の検証と範囲 F367・F811の実行台帳

### 採用前の比較

Reml の標準 `request` は既に構築した値を借用して送信する。公式 `request` は値を新たに構築し、`send` がその要求を消費する。標準入口で同じ値から2回送信でき、公式入口では送信後の再使用を型検査が拒否した。Go の `NewRequest` と `Client.Do` も構築と送信を分け、`Do` は HTTP の非 2xx 応答を転送エラーにしない。Reml の標準入口でもループバックの 404 は `Ok` となった。 [Reml の標準 HTTP](../../../std/net/reference.md#6-stdnethttp) [Reml の公式 HTTP](../reference.md#3-http第1-slice-api) 検証 [Go `NewRequest`](https://pkg.go.dev/net/http#NewRequest) [Go `Client.Do`](https://pkg.go.dev/net/http#Client.Do)

構築と送信に別名を付ける方式は副作用の入口を見つけやすく、両パッケージが共存するコードで旧呼出しを段階的に移行できる。要求全体を消費する方式は使用済みの値を型検査で追跡できる。再試行にはファクトリーや再構築の契約が要る。再使用可能な要求データと一回だけ読める本文を型で分ける方式なら両用途を表現できるが、既存の `Request` と本文の所持・再生条件を見直す必要がある。
