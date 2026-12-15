# libuicomponents への反映

**同期確認済み**　2026年12月15日、元のローカル `main` に `codex/uic-layout` を早送りで統合し、[基準版](../sources.toml)を `2cb45d45bd6595fdf7b4c12845ad18baf83a6f24` に更新した。全26ファイルが一致した。[統合時の検証](README.md#sync-20261215)を参照。

## UIC-001　配置と入力を維持した並べ替え

2026年12月14日。取り込み元 `069d9b8a439664d28e2f63e4a21144461a50224e` のルート全体を `b6576dcb` で取り込んだ。取り込み時のツリーは `14c617efb8e49903ab37d608dc99fab675dd200b`。

[配置](../libraries/libuicomponents/include/uicomponents/layout.h) と `uic_move_before` を追加し、既存の構造体と関数は維持した。依存追加なし。[単体試験](../libraries/libuicomponents/tests/layout.c) を含む CTest 12件が macOS arm64 で成功。`UIC-001.patch` を独立した元の構成へ適用し、全ファイルの一致と同じ12件の成功を確認。IDE は17件のテストと8画面の比較に成功。

**提案時の記録**　Reml 側 `50587e7f`。ローカルの `codex/uic-layout` に `2cb45d45bd6595fdf7b4c12845ad18baf83a6f24` として反映し、ツリー `fe7a4840058aa2d2f2f6837b5954c61a94f19d9c` と一致した。Rust から配置・並べ替え・削除・操作の3件に成功。
