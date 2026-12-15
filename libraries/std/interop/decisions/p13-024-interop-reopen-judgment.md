# P13-024 Interop 8型 separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判断

- `ConstPtr<T>` は非所有・不変のraw pointer tokenを表すopaque型とする。bitwise copyでownerを増減せず、構築・逆参照・castは`unsafe` raw operation ownerだけに許可する。未接続raw operationは実証なしにsupportedへ昇格しない。
- `FfiArgs` は仕様どおり`Span<U8>`の意味aliasとする。現行contractの`Bytes` aliasはE1で修正し、typed DSLの`List<FfiValue>`と混同しない。top-level serialized ABIとtyped DSLは別境界として維持する。
- `FfiCapability` は利用者がfield literalで偽造できないregistry-issued opaque tokenとする。runtimeの`id` / `stage`は内部identity metadataであり、仕様上の`call_function` / `sandbox` / `audit`はtoken fieldではなく検証・実行serviceの責務へ移す。
- `FfiError` は`kind`、`message`、`library_path`、`symbol_name`を持つ公開immutable recordとする。Rust側のdiagnostic/severity/extensions/audit metadataは情報保存projectionとして保持し、native C ABIの文字列だけのErr payloadはE3で型付きcarrierへ置換する。
- `FfiFnSig` は`params`、`returns`、`variadic`を情報保存するoperation-generated opaque immutable descriptorとする。仕様の`FfiSignature`は同一概念の旧称として`FfiFnSig`へ統合し、利用者のraw record構築は許可しない。
- `FfiType` はrecursive ABI type graphを情報保存するoperation-generated opaque immutable descriptorとする。Rust enumをsemantic ownerとし、native初期providerの`int` / `double`文字列は内部carrierであって公開identityではない。pointer/struct/enum/function descriptorはprovider接続までstable unsupportedを維持する。
- `FfiLibrary` はnameとOS library foreign ownerを所有するopaque shared handle、`FfiRawFn`はsymbol/signatureとlibrary ownerを保持するopaque callable handleとする。いずれもgeneric `inc_ref` / `dec_ref`でcopy/dropし、`FfiRawFn`生存中のpremature `dlclose`を禁止する。
- native dynamic FFIはfeature有効なmacOS aarch64で同一snapshot AOTを実証する。Wasmはnative FFI unsupported、JIT/Linux/Windowsは未監査のまま非昇格とする。

## findingの解決先

| finding | 解決checkpoint |
|---|---|
| IC01〜IC05 | E1 仕様・型意味論 |
| IC06 | E3 provider・owner graph |
| IC07 | E2 frontend / E3 provider-owner |
| IC08 | E4 AOT・target |

この判断は8型のshape、構築権限、owner graph、failure carrierを同期する限定reopenである。raw pointer操作の安全化なき昇格、capability tokenの利用者構築、未監査targetのsupported化は許可しない。
