# Web サーバーを作る

[main.reml](main.reml) はループバックで HTTP を待ち受け、10件を処理すると終了します。`Http.get` と `Http.post` でハンドラを登録し、受信したヘッダー、クエリ、JSON、フォームを読み取ります。

| リクエスト | 応答 |
| --- | --- |
| `GET /` | 200、`text/html; charset=utf-8` の書名フォーム |
| `GET /health?probe=1` | 200、JSON の `{"status":"ok"}` |
| `POST /inspect?probe=1` | 200、パス、クエリ、受信した `Content-Type`、JSON 本文 |
| `POST /submit` | 200、フォームから復号した書名 |
| `GET /start` | 303、`Location: /` |
| `GET /missing` | 404、空の本文 |

## 実行する

標準ライブラリの [`std.net.http.server`](../../../../libraries/std/net/http-server.md) を使います。待ち受けには権限 `net.tcp.listen` が要ります。macOS arm64 の LLVM AOT で確かめています。

```bash
reml run --engine aot --capability net.tcp.listen --timeout-ms 60000 \
  docs/examples/networking/web_server/main.reml
```

別のターミナルから要求を送ります。

```bash
curl -i http://127.0.0.1:8080/
curl -i 'http://127.0.0.1:8080/health?probe=1'
curl -i 'http://127.0.0.1:8080/inspect?probe=1' \
  -H 'Content-Type: application/json; charset=UTF-8' \
  --data '{"pages":48}'
curl -i http://127.0.0.1:8080/submit --data-urlencode 'title=Reml 入門'
curl -i http://127.0.0.1:8080/start
curl -i http://127.0.0.1:8080/missing
```

`/inspect` のハンドラは、`Request.url.query` から `probe=1` を読み、`Http.header` で受信時の `Content-Type` を取得します。`Http.query` と `Http.require_one` は、同じクエリから `probe` の値 `1` を取り出します。

ビルド済みのコンパイラで `python3 docs/examples/networking/web_server/verify.py` を実行すると、10件の応答を照合します。受信ヘッダーとクエリのほか、不正な JSON、異なるメディア型、フォーム項目の重複、不正な符号化、要求上限での終了を確認します。 [期待出力](expected.stdout)
