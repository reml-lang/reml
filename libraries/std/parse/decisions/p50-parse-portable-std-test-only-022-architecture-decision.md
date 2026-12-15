# P50 parse test-only 022 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

状態: `APPROVED_FOR_C2`

8 APIは`p50-parse-test-only-022`の完全署名を正本とする。parser、feeder、config、outcome、literal textはborrowし、stream outcome、status文字列、ParseResult、Parserはownedで返す。

`run_stream`と`run_stream_v2`は世代別configを混在させず、feederのtext/bytes modeをsessionへ保存する。finished初期feederは同じ呼出しで終端し、不正argumentとv2 unsupported planは別診断でfail-closeしてbatchや別世代へfallbackしない。

statusはv1の4状態とv2のbackpressure追加をsealed集合とし、不正・世代違いはowned `failed`へ畳む。to_resultはterminal payloadをretainした独立owned resultを返し、nonterminal・不正・世代違いはnull-field failure carrierとする。どちらもoutcomeを消費しない。

`string`はUTF-8 byte-exact prefixとしてv1/v2でstreamableとする。`string_case_insensitive`はNFKC simple casefoldで照合し入力側表記を返すが、正規化前の入力幅を有限に証明できないためbatch/v1だけを成功面とし、v2は`parse.stream.v2.unsupported_plan`へfail-closeする。emptyは非消費成功、mismatchは非消費failureとする。C2ではこれらをDarwin arm64 fresh LLVM AOTで実証し、Wasm full-providerはfail-closeを維持する。
