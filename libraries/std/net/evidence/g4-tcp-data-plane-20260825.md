# G4 TCP data-plane 実装・公開境界証拠

記録日: `2026-08-25 JST`

## 公開契約

- `std.net.socket.tcp.read(stream, max_bytes) -> Result<Bytes, NetError>`
- `std.net.socket.tcp.write(stream, bytes) -> Result<Int, NetError>`
- `std.net.socket.tcp.shutdown(stream, mode) -> Result<(), NetError>`
- `ShutdownMode::{Read, Write, Both}`

`read`は1回のreadを行い、要求数未満のpartial readを成功として返す。EOFは空`Bytes`である。`write`は1回のwriteが受理したバイト数を返す。`shutdown`はhalf-closeを表現し、`close`はhandleを失効させる別操作である。

## native runtime検証

`runtime/src/lib.rs`の`rndpech_tcp_data_planeはpartial_eof_shutdownとcloseを固定する`は、動的に割り当てたloopback portで次を固定する。

1. 4 byteを2 byteずつ読むpartial read
2. 4 byte writeの戻り値
3. `ShutdownMode::Write`相当のhalf-close
4. peer close後のEOF
5. close後のread拒否

`rndpech_tcp_readは不正な上限をio前に拒否する`は、`max_bytes = 0`がI/O前に`net.tcp.read_invalid_limit` / `ProtocolViolation`となることを固定する。上限は1〜16 MiBである。

検証コマンド:

```console
cargo test --manifest-path runtime/Cargo.toml --lib rndpech_tcp
```

## MIR公開CLI境界

次のdirect fixtureはfrontendを通過し、MIR dispatchで対象operation IDごとの失敗になる。

```text
docs/books/programming/examples/V11/check/tcp_read_direct.reml
execution.mir.operation_unsupported: MIR engine does not implement operation: std.net.socket.tcp.read

docs/books/programming/examples/V11/check/tcp_write_direct.reml
execution.mir.operation_unsupported: MIR engine does not implement operation: std.net.socket.tcp.write

docs/books/programming/examples/V11/check/tcp_shutdown_direct.reml
execution.mir.operation_unsupported: MIR engine does not implement operation: std.net.socket.tcp.shutdown
```

したがって、native runtimeのnarrow supportと、MIR engineのunsupportedを混同しない。
