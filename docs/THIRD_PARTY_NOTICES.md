# サードパーティライセンス告知

この文書は Reml リポジトリで使用する外部データ／ソフトウェアのライセンス情報を集約します。再配布物の更新時は、該当セクションへ追記してください。

## Unicode Conformance テストデータ

- **提供元**: Unicode, Inc.
- [試験データの出典と検証手順](../tests/data/unicode/README.md)と[同梱の Unicode License](../tests/data/unicode/LICENSE-UNICODE)を参照。
- `UAX29/GraphemeBreakTest` は 16.0.0 と 15.1.0、`UAX15/NormalizationTest` は 17.0.0 と 15.1.0。各組の旧版は再現用に保管。
- `UCD/CaseFolding` は 17.0.0。`UCD/EastAsianWidth` は 15.1.0 の幅表で、Python の `unicodedata.east_asian_width` から生成した。
- [6ファイルの SHA-256](../tests/data/unicode/SHA256SUMS) と[ファイル別の出典](../THIRD_PARTY_LICENSES.md)を更新時に照合する。

---

[取り込み元別の表示一覧](../THIRD_PARTY_LICENSES.md)と[配布時の収集手順](../libraries/native/notices/README.md)を確認する。新たな資産を追加した場合は、以下のテンプレートに従って追記してください。

```
## ライブラリ／データ名
- **提供元**:
- **利用ファイル**:
- **バージョン**:
- **ライセンス**:
- **用途**:
- **備考**:
```
