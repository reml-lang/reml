# Unicode 公開データ

このディレクトリには Unicode Consortium が公開している UAX #29 等のテスト
データを格納しています。現在の構成:

| ファイル | バージョン | 出典 | 用途 |
| --- | --- | --- | --- |
| `UAX29/GraphemeBreakTest-16.0.0.txt` | Unicode 16.0.0 | [Unicode Consortium](https://www.unicode.org/Public/16.0.0/ucd/auxiliary/GraphemeBreakTest.txt) | 拡張書記素クラスタの公式試験1,093件 |
| `UAX15/NormalizationTest-17.0.0.txt` | Unicode 17.0.0 | [Unicode Consortium](https://www.unicode.org/Public/17.0.0/ucd/NormalizationTest.txt) | 4つの正規化形式の公式試験20,034件 |
| `UCD/CaseFolding-17.0.0.txt` | Unicode 17.0.0 | [Unicode Consortium](https://www.unicode.org/Public/17.0.0/ucd/CaseFolding.txt) | 完全な Default Case Folding の写像1,585件（`C` / `F`） |
| `UCD/EastAsianWidth-15.1.0.txt` | Unicode 15.1.0 | https://www.unicode.org/Public/15.1.0/ucd/EastAsianWidth.txt | `runtime/src/text/width.rs` / `tests/unicode_width_mapping.rs` が参照する幅クラス定義 |

- ライセンスは[同梱のUnicode License](LICENSE-UNICODE)を参照してください。
- 分割と正規化の旧15.1.0データは再現用です。現行分と旧版を含む6ファイルの [SHA-256 一覧](SHA256SUMS) を同梱しています。幅表は Python の `unicodedata.east_asian_width` から生成したもので、公開原本とはバイト列が異なります。

## 更新手順

1. 対象の版を選び、上表で示す出典とデータ内の版を照合します。生成したデータの場合は入力と生成方法を記録します。
2. `UAX15/`、`UAX29/`、`UCD/` に版を付けた名前で保存します。表の版、出典、件数と、下記の利用側の試験を更新します。
3. 取得元で検証した値と `shasum -a 256` の出力を比較し、該当する行だけを更新します。データ、ハッシュと利用側の変更を同じコミットに含め、更新理由を記録します。
4. ルートから次のコマンドを実行し、ハッシュと実行件数を確認します。

```sh
(cd tests/data/unicode && shasum -a 256 -c SHA256SUMS)
cargo test --locked --manifest-path runtime/Cargo.toml --features unicode_full \
  --test grapheme_conformance --test normalization_conformance \
  --test unicode_case_width --test unicode_width_mapping
```
