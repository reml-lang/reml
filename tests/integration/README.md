# 複数の部品を使う試験

| 確かめること | 入力と期待値 | ルートからの実行 |
| --- | --- | --- |
| 言語処理系の構文解析から実行まで | [入力と実行条件](language/inputs/README.md)、[出力](language/expected/)、[スキーマ](language/schemas/) | `node dev/scripts/language_impl_samples/baseline.mjs --check-manifest`、`dev/examples/run_examples.sh --suite language_impl_samples` |
| ネイティブ命令の検証とリンク | [入力](native/inputs/README.md)、[監査記録](native/expected/) | `dev/examples/run_examples.sh --suite native` |
| C からの呼び出し | [ホストと公開 ABI](native/inputs/embedding/README.md) | `tests/integration/native/inputs/embedding/build_and_run.sh` |
| FFI と DSL | [入力](ffi/inputs/dsl/README.md)、[出力](ffi/expected/)、[Windows での手順](ffi/inputs/windows/README.md) | 連携ごとに案内に従う。macOS arm64 の生成コードは[専用の入力と試験](../../dev/ci/interop/README.md)を使う。 |
| 効果と権限の組み合わせ | [設定と監査の見本](effects/README.md) | [権限設定の手順](effects/cli-commands.md)で使う。効果規則の検査は `python3 dev/examples/check_conformance.py --area control --mode rules` で行う。 |

処理系を個別に調べる場合は、[検証用入力の一覧](../examples/README.md)から担当の試験を選びます。
