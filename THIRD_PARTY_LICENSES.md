# サードパーティライセンス一覧

Reml リポジトリで再配布している主要サードパーティデータのライセンス情報を以下にまとめる。[告知と確認手順](docs/THIRD_PARTY_NOTICES.md)も参照すること。

| 名称 | 対象ファイル | バージョン | 配置パス | ライセンス / 出典 | 用途 |
| --- | --- | --- | --- | --- | --- |
| Unicode UAX #29 GraphemeBreakTest | `GraphemeBreakTest-16.0.0.txt`、`GraphemeBreakTest-15.1.0.txt` | 16.0.0、15.1.0 | `tests/data/unicode/UAX29/` | [16.0.0](https://www.unicode.org/Public/16.0.0/ucd/auxiliary/GraphemeBreakTest.txt)、[15.1.0](https://www.unicode.org/Public/15.1.0/ucd/auxiliary/GraphemeBreakTest.txt) | 書記素分割 |
| Unicode UAX #15 NormalizationTest | `NormalizationTest-17.0.0.txt`、`NormalizationTest-15.1.0.txt` | 17.0.0、15.1.0 | `tests/data/unicode/UAX15/` | [17.0.0](https://www.unicode.org/Public/17.0.0/ucd/NormalizationTest.txt)、[15.1.0](https://www.unicode.org/Public/15.1.0/ucd/NormalizationTest.txt) | 正規化 |
| Unicode CaseFolding | `CaseFolding-17.0.0.txt` | 17.0.0 | `tests/data/unicode/UCD/` | [17.0.0](https://www.unicode.org/Public/17.0.0/ucd/CaseFolding.txt) | 大文字と小文字を区別しない比較 |
| Unicode EastAsianWidth | `EastAsianWidth-15.1.0.txt` | 15.1.0 | `tests/data/unicode/UCD/` | Python の `unicodedata.east_asian_width` から生成。[参考データ](https://www.unicode.org/Public/15.1.0/ucd/EastAsianWidth.txt) | 文字幅 |

- [同梱の Unicode License](tests/data/unicode/LICENSE-UNICODE)、[6ファイルの SHA-256](tests/data/unicode/SHA256SUMS)、[出典と検証手順](tests/data/unicode/README.md)を参照。分割と正規化の15.1.0は過去の試験の再現用。
- 追加で Unicode データを導入する場合は、上表に行を追加し、本ファイルと `docs/THIRD_PARTY_NOTICES.md` の双方を更新すること。

## 個別の表示を保持する資産

| 対象 | 表示と確認先 |
| --- | --- |
| Unicode の試験データ | [同梱の利用条件](tests/data/unicode/LICENSE-UNICODE) |
| proc_macro_crate | [MIT](runtime/third_party/proc_macro_crate/LICENSE-MIT) または [Apache-2.0](runtime/third_party/proc_macro_crate/LICENSE-APACHE) |
| 軽量 IDE の yyjson | [同梱のライセンス](tools/ide/native/third_party/yyjson/LICENSE) |
| ネイティブライブラリ | [取り込み元の記録](libraries/native/sync/README.md)、[libcocoa](libraries/native/libraries/libcocoa/LICENSE)、[libimebridge](libraries/native/libraries/libimebridge/LICENSE)、[Reskia と由来の表示](libraries/native/overlays/reskia/LICENSE) |
| 配布する Rust 依存物 | [依存ごとの表示の収集と追加資料](libraries/native/notices/README.md) |

Reml が提供する部分の許諾は [LICENSE](LICENSE) に記載する。[同じ条件で提供する C ライブラリ13件](libraries/native/sync/README.md)は登録情報に `MIT OR Apache-2.0` と記載した。独立したライブラリに既存の許諾がある場合は、その表示も保存する。
