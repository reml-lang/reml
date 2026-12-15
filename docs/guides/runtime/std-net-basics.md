# `std.net` 実践ガイド

リポジトリの[通信サンプル](../../../tests/examples/practical/std_net/README.md)を入口に、ループバックでHTTP、UDP、TCPを確認します。通信を使う設計とテストの組み立て方は[Remlプログラミング V11](../../books/programming/volumes/V11-network-data-exchange.md)で扱います。公開APIと対応条件は[`std.net` の参照資料](../../../libraries/std/net/reference.md)にあります。

## 試す操作を選ぶ

| 操作 | 確認する内容 | サンプル |
| --- | --- | --- |
| HTTP GET | URLの構成、パスとクエリ、レスポンス | [http_get](../../../tests/examples/practical/std_net/http_get/canonical.reml) |
| HTTP POST | リクエスト本文と応答、監査記録 | [http_post](../../../tests/examples/practical/std_net/http_post/canonical.reml) |
| UDP | bind、送受信、close | [udp_send](../../../tests/examples/practical/std_net/udp_send/canonical.reml)、[udp_recv](../../../tests/examples/practical/std_net/udp_recv/canonical.reml)、[udp_close](../../../tests/examples/practical/std_net/udp_close/canonical.reml) |
| TCP | 接続、待ち受け、受理、両端の解放 | [tcp_connect](../../../tests/examples/practical/std_net/tcp_connect/canonical.reml)、[tcp_listen](../../../tests/examples/practical/std_net/tcp_listen/canonical.reml)、[tcp_accept](../../../tests/examples/practical/std_net/tcp_accept/canonical.reml)、[tcp_close](../../../tests/examples/practical/std_net/tcp_close/canonical.reml)、[tcp_listener_close](../../../tests/examples/practical/std_net/tcp_listener_close/canonical.reml) |

## 実行条件と結果を確認する

1. サンプルのエンドポイントと、対象エンジンが提供する実行経路を確認します。HTTP GETとPOSTの例では、`127.0.0.1:18080` で応答する試験用サーバーが必要です。UDP・TCPの例によっては先に相手側を起動します。
2. アドレスやポートが別のプロセスに使われていないことを確認し、サンプルが要求するCapabilityを付与します。実行環境、相手側の準備、監査結果はサンプルREADMEの各節を参照してください。
3. まず成功値を確認し、次に不正な応答や接続失敗を試します。HTTPでは `path + ?query` が送られ、URLのフラグメントは送られません。リクエストとレスポンスの監査記録も確認できます。 [成功時の期待結果](../../../tests/expected/runtime_smoke/net/current/README.md) [失敗時の期待結果](../../../tests/expected/runtime_smoke/net/failure/current/README.md)

旧本文の検証経緯はこのファイルのGit履歴から参照できます。

<a name="目的"></a>
<a name="正本の役割分担"></a>
<a name="url-解析から-http-get-まで"></a>
<a name="udp-送信"></a>
<a name="udp-受信"></a>
<a name="udp-close"></a>
<a name="tcp-connect"></a>
<a name="tcp-listen"></a>
<a name="tcp-accept"></a>
<a name="tcp-close"></a>
<a name="監査メタデータの最小セット"></a>
<a name="practical--runtime-bridge-の-current-境界"></a>
<a name="関連ドキュメント"></a>
