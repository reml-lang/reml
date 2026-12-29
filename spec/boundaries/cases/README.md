# 外部との連携の適合例

規則上の期待値を入力と同じ分野で管理します。ルートで次のコマンドを実行してください。

```sh
python3 dev/examples/check_conformance.py --area boundaries
```

規則の検査では、受理、拒否、警告を区別します。診断は規則が要求するコードを照合し、表示や行番号は固定しません。旧入力の終了状態と診断列は[別の手順](../../../tests/conformance/core.md)で比較します。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [DSL の公開と拡張](../dsl.md) | [S1-1-B1_1-E03-dsl-entry-value](matrix/S1-1-B1_1-E03-dsl-entry-value.reml) | 拒否 `language.attribute.invalid_target` |
| [ネイティブ連携](../native-interop.md) | [extern-link](ffi/extern-link.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [extern-link-invalid-name](ffi/extern-link-invalid-name.reml) | 拒否 `language.attribute.invalid_arguments` |
| [ネイティブ連携](../native-interop.md) | [extern-signatures](ffi/extern-signatures.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [function-address](ffi/function-address.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [function-address-closure](ffi/function-address-closure.reml) | 拒否 `ffi.contract.function_pointer_closure` |
| [ネイティブ連携](../native-interop.md) | [function-pointer-storage](ffi/function-pointer-storage.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [generic-pointer-access](ffi/generic-pointer-access.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [generic-pointer-access-unconstrained](ffi/generic-pointer-access-unconstrained.reml) | 拒否 `type.c_pointer.pointee_unsupported` |
| [ネイティブ連携](../native-interop.md) | [pointer-atomics](ffi/pointer-atomics.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [pointer-atomics-order](ffi/pointer-atomics-order.reml) | 拒否 `type.atomic.memory_order_invalid` |
| [ネイティブ連携](../native-interop.md) | [pointer-atomics-value](ffi/pointer-atomics-value.reml) | 拒否 `type.atomic.value_unsupported` |
| [ネイティブ連携](../native-interop.md) | [shared-atomic](ffi/shared-atomic.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [shared-atomic-value](ffi/shared-atomic-value.reml) | 拒否 `type.atomic.value_unsupported` |
| [ネイティブ連携](../native-interop.md) | [pointer-held](ffi/pointer-held.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [pointer-held-moved](ffi/pointer-held-moved.reml) | 拒否 `ownership.unique.use_after_move` |
| [ネイティブ連携](../native-interop.md) | [pointer-held-read](ffi/pointer-held-read.reml) | 拒否 `type.c_pointer.held_not_shareable` |
| [ネイティブ連携](../native-interop.md) | [pointer-cast-unresolved](ffi/pointer-cast-unresolved.reml) | 拒否 `type.c_pointer.cast_target_unresolved` |
| [ネイティブ連携](../native-interop.md) | [pointer-equality](ffi/pointer-equality.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [pointer-offset-cast](ffi/pointer-offset-cast.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [layout_api](layout/layout_api.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [S1-1-B4e-E02-extern-block](matrix/S1-1-B4e-E02-extern-block.reml) | 受理 |
| [ネイティブ連携](../native-interop.md) | [S1-1-B4e-E03-extern-fn-single](matrix/S1-1-B4e-E03-extern-fn-single.reml) | 受理 |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、外部との連携に移した旧基本例と規則別の入力 12 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
