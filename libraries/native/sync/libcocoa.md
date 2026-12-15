# libcocoa への反映

**同期確認済み**　2026年12月15日、元のローカル `main` に `codex/co-key-release` を早送りで統合し、[基準版](../sources.toml)を `2148a91b2f9530eeefd5011072951de15d933835` に更新した。全249ファイルが一致した。[統合時の検証](README.md#sync-20261215)を参照。

## CO-001　キー解放の通知

2026年12月14日。基準版 `8a24b538d686cbbffea75bce9ebce99167c0f2cb` に `libcocoa_input_view_set_key_release` を追加。未登録なら従来どおり上位のビューに渡す。登録時は `keyUp:` のキー情報を通知し、文字入力処理には戻さない。コールバック構造体の大きさは変更しない。

固定版へ差分を適用したツリー `740493ec4ecf139f1fba1bfa8e95a2614a473fd6` は取り込み側と一致し、macOS arm64 で CTest 55件成功。[WH-002](libwindowhost.md) の実窓試験でキー解放を検査する。

**提案時の記録**　Reml 側は `4dba94cd`。元のローカルブランチ `codex/co-key-release` の `2148a91b2f9530eeefd5011072951de15d933835` とツリーが一致した。軽量 IDE の17試験と8画面の比較、Reml 実窓試験に成功。
