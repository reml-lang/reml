# vendor.miniaudio

[miniaudio](https://miniaud.io/) は、音声機器の入出力とミキサーを1つのヘッダーで提供する。`std.audio` の機器を受け持つ [libaudiohost](../../native/libraries/libaudiohost) と、機器なしのミキサーの [libaudiomix](../../native/libraries/libaudiomix) が `miniaudio.h` を取り込む。

| 項目 | 内容 |
| --- | --- |
| 取得元と版 | [miniaudio 0.11.26](https://github.com/mackron/miniaudio/releases/tag/0.11.26) の [miniaudio.h](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/miniaudio.h) と [LICENSE](https://raw.githubusercontent.com/mackron/miniaudio/0.11.26/LICENSE)。ソースは取り込まない |
| 許諾 | MIT-0 とパブリックドメインから MIT-0 を選んだ。表示の義務はない |
| 照合 | [CMakeLists.txt](CMakeLists.txt) が両方のファイルの SHA-256 を確かめる |

## 構築

`miniaudio.h` と `LICENSE` を、リポジトリの外の同じディレクトリに置く。ビルドの途中で取得することはない。

| 使う場所 | 指定 |
| --- | --- |
| ランタイムと公開 CLI | 環境変数 `REML_AUDIO_MINIAUDIO_DIR` に絶対パスを設定する |
| [ネイティブ部品の試験](../../native/tests/audio/README.md) | CMake に `-DMINIAUDIO_DIR=<パス>` を渡す |

[miniaudio.c](miniaudio.c) から静的ライブラリ `audio_miniaudio` を1つだけ作る。[機器とミキサーの組み立て](../../native/audio/CMakeLists.txt)が両方から使い、実装を重複させない。復号、符号化、信号生成、リソース管理は組み込まない。`AUDIO_HOST` を偽にすると機器の入出力を、`AUDIO_MIX` を偽にするとミキサーを外す。2つの C ライブラリを単独でビルドするときは、それぞれの CMake が同じ版を照合する。

`REML_AUDIO_MINIAUDIO_DIR` を設定しないランタイムは miniaudio を組み込まず、`std.audio` の操作はすべて `Unavailable` を返す。
