# 文法とパーサーの適合例

[旧 ID の対応表](cases.json)に基本例 85 件と[規則別の 394 件](matrix.md)を登録しています。言語の入力は[各分野の規則](../../spec/README.ja.md#言語規則の適合例)の隣、パーサーコンビネーターの入力は[標準パーサー](../../libraries/std/parse/tests/core/README.md)の隣です。

[検査スクリプト](../../dev/examples/check_conformance.py)は `REML_FRONTEND` または `--frontend` で指定したフロントエンドを使います。指定しなければ `compiler/frontend/target/debug/reml_frontend` を使います。ルートから実行してください。

```sh
python3 dev/examples/check_conformance.py --check-index
python3 dev/examples/check_conformance.py --area control --mode rules
python3 dev/examples/check_conformance.py --area values --mode rules --reml tools/reml/target/debug/reml
python3 dev/examples/check_conformance.py --suite core
python3 dev/examples/check_conformance.py --area std/parse
```

- `--mode rules` は各分野の `cases/expectations.json` を使い、受理・拒否、警告、診断コード、推論した効果を確認します。`--reml` を付けると、実行時に保証される終了値と出力順も比較します。
- `--mode legacy` は旧 ID ごとの終了状態と診断コード列を測ります。新しい観測値を規則の期待値に採用しません。保存出力のない基本例 12 件、規則別 16 件は根拠を確認するまで未判定です。いずれの指定もなければ両方を実行します。
- 入力を移す前に `--report` で比較元を保存し、移動後は同じ版の処理系で `--baseline` と照合します。対象とする ID が比較元にない場合や、入力の SHA-256・終了状態・診断列が異なる場合は失敗します。

```sh
python3 dev/examples/check_conformance.py --mode legacy --report reports/conformance/before.json
python3 dev/examples/check_conformance.py --baseline reports/conformance/before.json --report reports/conformance/after.json
```

`dev/examples/run_examples.sh --suite spec_core` は[シナリオ表](../scenarios/phase4-scenario-matrix.csv)で指定した用例を確認する。フロントエンド固有の確認は `cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test spec_core` と、同じコマンドの対象を `--test language spec_core_attr::` に替えたものを実行する。旧 import などの負例を一般向けの教材に転用しない。

## 期待値の更新

下記は制御フローの例。意図した仕様変更があるときにだけ個別に実行し、差分を確認する。

```bash
# 正常終了シナリオ（stdout ゴールデン）
(cd compiler/frontend && \
  cargo run --quiet --bin reml_frontend -- \
    ../../spec/values/cases/core/control_flow/bnf-ifexpr-blocks-ok.reml \
    > ../../compiler/frontend/tests/golden/language/values/core/control_flow/bnf-ifexpr-blocks-ok.stdout)

# 診断シナリオ（diagnostic JSON ゴールデン）
(cd compiler/frontend && \
  cargo run --quiet --bin reml_frontend -- \
    --output json \
    ../../spec/values/cases/core/control_flow/bnf-loopexpr-unreachable-code.reml \
    | jq '.' \
    > ../../compiler/frontend/tests/golden/language/values/core/control_flow/bnf-loopexpr-unreachable-code.diagnostic.json)
```

言語の診断 JSON や標準出力の詳細は [フロントエンドの回帰資料](../../compiler/frontend/tests/golden/language/) に、標準パーサーの出力は [担当モジュール](../../libraries/std/parse/tests/expected/core/) に置きます。意図した変更と規則を確認し、[出力の登録](../expected/catalog.json)と対応表を一緒に更新してください。
