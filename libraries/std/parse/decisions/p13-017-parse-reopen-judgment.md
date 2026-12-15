# P13-017 Parse 8型 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判定: **REOPEN APPROVED**。対象は`BinaryUInt`、`CommentPair`、`ConfigTriviaProfile`、`Continuation<T>`、`DemandHint`、`EmbeddedMode`、`EmbeddedNode<T>`、`Feeder`の8型に限定する。P05-D3とP10aの既存close、P50が所有する関数support状態、他のparse型を自動的に変更しない。

## 正準化判断

- `BinaryUInt`は`unsigned_wide`/`varint_wide`だけが生成する2-field operation-generated nominal readonly recordとする。`bit_width >= 0`、`bytes_be`はleading-zero-free big-endian、ゼロだけは`bit_width=0`かつ`[0]`を固定する。nested `Bytes`は結果recordが所有し、raw literal構築を拒否する。
- `CommentPair`は`start: Str`、`end: Str`、`nested: Bool`、`ConfigTriviaProfile`は`line: List<Str>`、`block: List<CommentPair>`、`shebang: Bool`、`hash_inline: Bool`、`doc_comment: Option<Str>`の利用者構築可能readonly input recordへ収束する。factoryのないopaque inputは維持しない。空token、同一start/endなど意味上の拒否はconsumer境界で副作用前に行う。
- `Continuation<T>`はP05-D3のunique-owned-handle判断を維持する。copy禁止、直接再束縛はmove、操作はborrow、`NeedMore`だけ再利用可能、terminal後はsession無効、scope退出でreleaseとする。
- `Feeder`はP05-D3のtyped ARC immutable value判断を維持する。入力chunkを独立所有し、copyはretain、last-dropで一度だけreleaseする。v1/v2は同じ公開型を共有する。
- `DemandHint`は現行providerが表現できるsealed opaque provider valueとして閉じる。`std.parse.stream.DemandHint()`は既定`More` hintを生成する互換入口とし、未宣言`TokenClass`を含むguide上のrecord literalはcurrent API例から外す。公開field/queryを追加する場合はP50で別判断を要求する。
- `EmbeddedMode`は`ParallelSafe=0`、`SequentialOnly=1`、`Exclusive=2`の3 variant closed sumとする。`EmbeddedMode::Variant`を正準constructorとし、dot/unqualified綴りは同一tagへの互換aliasとして保持する。
- `EmbeddedNode<T>`はoperation-generated opaque owned snapshotとし、Rust内部9-field layoutを公開しない。providerが存在する経路ではAST/CST/diagnosticsを再帰所有し、未接続経路は安定unsupportedかつ成果物非公開にする。

## 実行順

1. R1で仕様、guide、型意味論authoring、v3 declaration/constructor aliasを同期する。
2. R2でreadonly input、operation-generated record、opaque raw構築拒否、generic arity、unique copy拒否のfrontend正負例を閉じる。
3. R3でBinaryUInt/config nested owner、Continuation/Feeder既存lifecycle再検証、DemandHint/EmbeddedNode providerまたはstable unsupportedを閉じる。
4. R4でmacOS aarch64 AOT、failure、allocation/free、Wasm拒否、未監査target非昇格をfresh検証する。
5. R5でevidence v2、G0〜G11、正式slice gate、8型の`complete / input-ready`同期を行う。

根拠は`p13-017-parse-entry-audit.json`と[`std.parse`仕様](../reference.md)である。
