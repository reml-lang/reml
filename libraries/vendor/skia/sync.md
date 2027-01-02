# Reskia の部分取り込み

**同期確認済み**　2026年12月15日、元のローカル `main` に `codex/reml-fontconfig` を早送りで統合し、[基準版](../../native/sources.toml)を `579b026e0c95cffa439bdd646de0e97a41c50ddb` に更新した。対象8ファイルのパス、モード、内容が一致した。[統合時の検証](../../native/sync/README.md#sync-20261215)を参照。

## RS-001　Linux の Fontconfig と C API

2026年12月14日 20時26分13秒 JST に作業開始。元の `a082c67920f24d4b45d96aadb2413f57d4b00dc5` と `vendor/skia-upstream` の公開宣言を比較した。公開宣言は `SkFontMgr_New_FontConfig` の第2引数にスキャナーを要求する。元のラッパーは第1引数だけを渡していた。

当初の基準版から [LICENSE](reskia/LICENSE) と下表の7ファイルだけを `b31eed45` で取り込んだ。元のルートからの相対パスと実行属性を保持している。ビルド成果物、Skia のソース、フォント本体、その他の第三者依存物は含めない。

| 元のパス | 動作 |
| --- | --- |
| `skia/capi/sk_font_mgr_fontconfig.h` と `.cpp` | C17 から読み込める公開宣言にし、実装側で FreeType のスキャナーを渡す。関数名と引数は維持 |
| `skia/capi/sk_string.h` | `SkString_insertS64` と `SkString_appendS64` の引数を実装と同じ `int64_t` に統一。型別名が `long` になる環境でも宣言が一致 |
| `skia/capi/sk_raster_handle_allocator.cpp` | Skia のヘッダーより前に `memory` をインクルード |
| `skia/handles/static_sk_image_generator-internal.h`、`static_sk_blend_mode-internal.h`、`static_std_function_void_void-internal.h` | `memory`、`optional`、`functional` を Linux でも明示 |

[構築手順](../../native/tests/README.md#linux-の-reskia-接続試験)。C++20 と `RESKIA_ENABLE_FONTCONFIG_CAPI=ON` が必要。修正した部分ツリーは `71ebb47aec1c7c8910c93bae9276709e99fad8c6`。元の固定版に差分を適用した全体ツリーは `3a4ae7b86bd12e16f030b17d892a74289b6427d7`。8ファイルを個別に照合済み。macOS では通常の Core Text 経路で結合試験3件、IDE 17件と8画面の比較に成功した。

Alpine Linux 3.22.8 arm64 の共有ライブラリは未解決シンボルを禁止してリンクできた。試験版の SHA-256 は `51ae0d03ead7fdcca5794271db074cf28a26fd2f5d4a3d8e597859b9acc443f8`。Linux 用の最小構成は Reml の結合試験に限定する。

**提案時の記録**　Reml の `644a520e` から `cargo xtask native-sources patch reskia b31eed45` で出力した差分は試験用と同一。元のローカルブランチ `codex/reml-fontconfig` の `579b026e0c95cffa439bdd646de0e97a41c50ddb` に反映した。
