# RNDPECH G2 direct operation preflight

観察日: `2026-08-25 JST`

次のfixtureは関数値のfield accessではなく、対象operationをcall expressionとして含む。公開CLIのMIR preflightを実行し、すべて対象canonical pathを含む`execution.mir.operation_unsupported`へ到達した。

| fixture | operation | exit | diagnostic |
|---|---|---:|---|
| `http_client_direct.reml` | `std.net.http.client` | 1 | `execution.mir.operation_unsupported` |
| `http_request_direct.reml` | `std.net.http.request` | 1 | `execution.mir.operation_unsupported` |
| `tcp_connect_direct.reml` | `std.net.socket.tcp.connect` | 1 | `execution.mir.operation_unsupported` |
| `udp_bind_direct.reml` | `std.net.socket.udp.bind` | 1 | `execution.mir.operation_unsupported` |

実行形:

```text
tools/reml/target/debug/reml run --engine mir <fixture>
```

これによりG0のHTTP/socketに残っていた「operation呼出し前に`type_contract_missing`」という観測限界を解消した。これは非対応の正確なpreflight証拠であり、runtime request/connectを実行した証拠ではない。

