# 属性とコンパイル時評価の適合例

規則上の期待値を入力と同じ分野で管理します。ルートで次のコマンドを実行してください。

```sh
python3 dev/examples/check_conformance.py --area compile-time
```

規則の検査では、受理、拒否、警告を区別します。診断は規則が要求するコードを照合し、表示や行番号は固定しません。旧入力の終了状態と診断列は[別の手順](../../../tests/conformance/core.md)で比較します。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [属性契約](../attributes.md) | [bnf-attr-cfg-let-gate-ok](core/attributes/bnf-attr-cfg-let-gate-ok.reml) | 受理 |
| [属性契約](../attributes.md) | [derive-encode-decode-ok](core/attributes/derive-encode-decode-ok.reml) | 受理 |
| [属性契約](../attributes.md) | [derive-newtype-error](core/attributes/derive-newtype-error.reml) | 拒否 `typeclass.derive.unsupported` |
| [属性契約](../attributes.md) | [derive-unknown-trait-error](core/attributes/derive-unknown-trait-error.reml) | 拒否 `typeclass.derive.unsupported` |
| [属性契約](../attributes.md) | [S1-1-B6a-E01-intrinsic-valid](matrix/S1-1-B6a-E01-intrinsic-valid.reml) | 受理 |
| [属性契約](../attributes.md) | [S1-1-B6a-E02-intrinsic-invalid](matrix/S1-1-B6a-E02-intrinsic-invalid.reml) | 拒否 `language.attribute.invalid_arguments` |
| [属性契約](../attributes.md) | [S1-1-B6c-E01-cfg-basic](matrix/S1-1-B6c-E01-cfg-basic.reml) | 受理 |
| [コンパイル時評価](../comptime.md) | [S1-1-B4a-E03-const-decl](matrix/S1-1-B4a-E03-const-decl.reml) | 受理 |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、属性とコンパイル時評価に移した旧基本例と規則別の入力 14 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
