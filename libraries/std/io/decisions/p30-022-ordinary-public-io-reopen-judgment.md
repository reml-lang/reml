# P30-022 ordinary public io 再開判断

現在の対応範囲は仕様・API 参照資料を優先します。

判断日時: 2026-09-09 14:35 JST

## 結論

`std.io.copy`、`std.io.metadata`、`std.io.remove`は、それぞれ`std.io.stream.copy`、`std.io.fs.metadata`、`std.io.fs.remove`へのcompatibility-forwarderとして維持する。旧名を削除せず、preludeや浅い別名も追加しない。

## C0で確定した境界

- 3つの正準targetはlogical projectionに存在するが、v3物理surface、frontend登録、実行routeはない。現行の物理surfaceは旧名3件だけである。
- `copy`と`metadata`はnative providerへ接続済みである。`copy`はpublic MIRでもscoped Reader/Writerの有効性を検査して実行できるが、正準target名の経路はない。
- `remove`は現行でも明示unsupportedであり、正準target追加を理由にproviderを推測接続しない。
- `copy`の正準signatureはworkbench/authoringの`fn<R, W>(reader: R, writer: W) -> Result<UInt, IoError>`を基準にする。仕様本文の`&mut` / `u64`表記と、生成frontend登録が型parameterを保持していないずれはC1で解消する。
- `metadata`は入力Pathから独立したnominal readonly snapshotを返す。旧名と正準名でowner graphを変えない。

## 次checkpoint

C1では3正準targetと旧名forwarder法則を仕様・authoring・frontendへ投影する。`copy`の型parameter/Reader/Writer制約を実際のtrait solverへ伝播し、論理API 1,771件／物理surface 1,434件を変えない。C2では既存native/MIR経路のcanonical rewrite、metadata所有権、removeのfail-closedをfresh証拠化する。
