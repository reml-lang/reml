# 文法の適合例

規則上の期待値を入力と同じ分野で管理します。ルートで次のコマンドを実行してください。

```sh
python3 dev/examples/check_conformance.py --area grammar
```

規則の検査では、受理、拒否、警告を区別します。診断は規則が要求するコードを照合し、表示や行番号は固定しません。旧入力の終了状態と診断列は[別の手順](../../../tests/conformance/core.md)で比較します。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [形式文法（EBNF）](../grammar.md) | [bnf-block-unclosed-brace-error](core/block/bnf-block-unclosed-brace-error.reml) | 拒否 `parser.syntax.expected_tokens` |
| [形式文法（EBNF）](../grammar.md) | [S1-1-B4b-E01-fn-basic](matrix/S1-1-B4b-E01-fn-basic.reml) | 受理 |
| [形式文法（EBNF）](../grammar.md) | [S1-1-B4b-E03-fn-default-args](matrix/S1-1-B4b-E03-fn-default-args.reml) | 受理 |
| [形式文法（EBNF）](../grammar.md) | [S1-1-B4g-E01-top-level-expr-disallowed](matrix/S1-1-B4g-E01-top-level-expr-disallowed.reml) | 拒否 `parser.top_level_expr.disallowed` |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、文法に移した旧基本例と規則別の入力 11 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
