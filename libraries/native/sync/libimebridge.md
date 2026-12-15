# libimebridge への反映

**同期確認済み**　2026年12月15日、元のローカル `main` に `codex/ime1-wayland-seat` を早送りで統合し、[基準版](../sources.toml)を `cd2649a84e4d7c98a5984e513df98bccd8f72ffa` に更新した。全62ファイルが一致した。[統合時の検証](README.md#sync-20261215)を参照。

## IME-001　Wayland の座席と入力接続

2026年12月15日。元の `b71be7c82d2f04a31d61658979b0a2afdd406b5b` を `b6576dcb` で取り込んだ。Sway 1.9 が最初の入力接続にだけ2窓目の enter を送信したため、ランタイム内の全窓で1本の text-input-v3 接続と通し番号を共有する。窓と入力フォーカスの一致を条件に有効化する。前の窓の通し番号による確定を捨てる。API・ABI の追加なし。公開済みの1座席1ランタイム、同一窓への重複接続禁止を実装で検査する。

Reml 側は `e1265c3fd1fec0f534d5a804f4471dbbca315ac5`。対象ツリーは `abd13c5e8e7de483f5130341b02cf244a124c1cb`。Ubuntu arm64 で [Wayland 試験](../libraries/libimebridge/tests/test_wayland.c) を含む CTest 3件に通常構成と ASan・UBSan 構成で成功した。Rust 実窓試験は 実装記録 を参照。

**提案時の記録**　元の基準版を独立した場所に展開し、`cargo xtask native-sources patch libimebridge b6576dcb` を適用した。macOS で単体試験3件が成功した。同じ差分を元リポジトリのローカルブランチ `codex/ime1-wayland-seat` に `cd2649a84e4d7c98a5984e513df98bccd8f72ffa` として反映し、ツリー ID が一致した。
