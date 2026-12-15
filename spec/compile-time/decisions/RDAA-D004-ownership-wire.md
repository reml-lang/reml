# RDAA-D004: ownership wire互換性

現在の対応範囲は仕様・API 参照資料を優先します。

- 状態: `Approved`
- 決定日時: `2026-09-02 16:32 JST`

canonical wire schemaを `reml.ffi-ownership/1` とする。各contractはschema version、extern identity、subject kind/index/name、mode、lifetime、allocator domain、destructor symbolを持つ。source aliasやraw argumentは書かない。

writerはv1だけを生成する。readerは旧関数単位`ownership: String`を意味推測せず`backend.mir.extern.ownership.legacy`、未知versionを`backend.mir.extern.ownership.schema_unsupported`で拒否する。移行中も曖昧なdual-writeは行わない。
