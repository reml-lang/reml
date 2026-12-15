# G3 URL・JSON portable slice 証拠

記録日: `2026-08-25 JST`

## URL

MIR engineに`std.net.url.parse/build/to_text`を実装した。`http`、`https`、`udp`を扱い、schemeとASCII hostの小文字化、HTTP/HTTPSのdefault port、path/query/fragment、percent triplet検証、IPv6 authorityを固定した。IDN変換を暗黙に行わず、非ASCII hostは`net.url.idn_unavailable`で拒否する。

native runtimeもHTTPS default portとcanonical serializationを同じoracleへ揃えた。HTTPSのHTTP requestはURL不正ではなく`net.http.tls_unavailable`として失敗する。

## JSON

MIR engineに`null/string/bool/number/array/object/stringify`を実装した。非有限数を拒否し、object key順、文字列escape、`None -> null`を決定的にした。native ownerとして`runtime/src/data/json.rs`にも同じ純粋計算契約を実装した。

## 検証

```console
cargo test --manifest-path compiler/interpreter/Cargo.toml rndpech_
cargo test --manifest-path runtime/Cargo.toml --lib rndpech_url_https_default_port_roundtrip_matches_mir_oracle
cargo test --manifest-path runtime/Cargo.toml --lib stringifyはescape_key順_noneと非有限数を固定する
cargo run --manifest-path tools/reml/Cargo.toml --bin reml -- run --engine mir docs/books/programming/examples/V11/check/url_surface.reml
cargo run --manifest-path tools/reml/Cargo.toml --bin reml -- run --engine mir docs/books/programming/examples/V11/check/json_surface.reml
```

上記のunit testと公開CLI fixtureはいずれも成功した。
