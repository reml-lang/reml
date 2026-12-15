# 規則ごとの適合例

旧 `spec_matrix` の ID は、移動後もファイル名または複数ファイルのプロジェクト名の先頭に残している。[旧 ID の対応表](cases.json)で入力と保存出力を対応付ける。検査は [基本例と同じ手順](core.md)で `--suite matrix` を指定する。初回移動時の入力は394本の Reml コードと4件のプロジェクト定義で、保存済みの標準出力は378件。期待値がないケースも実行する。

| 旧 ID | 担当と入力 | 保存済みの出力 |
| --- | --- | --- |
| S1-1、S1-2 | [言語規則の各分野](../../spec/README.ja.md#言語規則の適合例) | [処理系の回帰用 216 件](../../compiler/frontend/tests/golden/language/) |
| S2-1〜S2-7 | [parse](../../libraries/std/parse/tests/matrix/) | [73件](../../libraries/std/parse/tests/expected/matrix/) |
| S3-1 | [prelude](../../libraries/std/prelude/tests/matrix/) | [8件](../../libraries/std/prelude/tests/expected/matrix/) |
| S3-10 | [platform](../../libraries/std/platform/tests/matrix/) | [4件](../../libraries/std/platform/tests/expected/matrix/) |
| S3-11 | [testing](../../libraries/std/testing/tests/matrix/) | [6件](../../libraries/std/testing/tests/expected/matrix/) |
| S3-16 | [dsl](../../libraries/std/dsl/tests/matrix/) | [4件](../../libraries/std/dsl/tests/expected/matrix/) |
| S3-18 | [system](../../libraries/std/system/tests/matrix/) | [3件](../../libraries/std/system/tests/expected/matrix/) |
| S3-2 | [collections](../../libraries/std/collections/tests/matrix/) | [5件](../../libraries/std/collections/tests/expected/matrix/) |
| S3-3 | [text](../../libraries/std/text/tests/matrix/) | [14件](../../libraries/std/text/tests/expected/matrix/) |
| S3-4 | [numeric](../../libraries/std/numeric/tests/matrix/) | [8件](../../libraries/std/numeric/tests/expected/matrix/) |
| S3-5 | [io](../../libraries/std/io/tests/matrix/) | [12件](../../libraries/std/io/tests/expected/matrix/) |
| S3-6 | [diagnostics](../../libraries/std/diagnostics/tests/matrix/) | [2件](../../libraries/std/diagnostics/tests/expected/matrix/) |
| S3-7 | [config](../../libraries/std/config/tests/matrix/) | [17件](../../libraries/std/config/tests/expected/matrix/) |
| S3-8 | [runtime](../../libraries/std/runtime/tests/matrix/) | 未収録 |
| S3-9 | [interop](../../libraries/std/interop/tests/matrix/) | [6件](../../libraries/std/interop/tests/expected/matrix/) |

## 追加と確認

`S<章>-<節>-<見出し>-<種類><番号>-<説明>.reml` の形式で登録する。例えば [S1-1-A1-E01](../../spec/source/cases/matrix/S1-1-A1-E01-utf8-string.reml) は UTF-8 の文字列の例。旧 import や再公開時の衝突を検証する負例も保持する。[用例の区分](../examples/catalog.json)と[検査の担当](../examples/suites.json)を確認し、新しい分野は[出力の登録](../expected/catalog.json)も更新する。試験ごとの終了値と診断コードを比較し、実行ごとに変わる ID や時刻は合否に使わない。
