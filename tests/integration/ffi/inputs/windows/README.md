# Windows FFI サンプル

Phase 2-3 FFI契約拡張のWindows x64検証用サンプルコード

## 概要

このディレクトリには、Windows x64 (MSVC ABI) 向けのFFI検証サンプルが含まれています。
各サンプルは `docs/plans/bootstrap-roadmap/2-3-ffi-contract-extension.md` および `docs/spec/3-9-core-async-ffi-unsafe.md` に基づいて作成されています。

## サンプル一覧

### 1. `messagebox.reml` - Win32 API 呼び出し

`show_message` と `show_yes_no` は、呼び出し元が用意したNUL終端のUTF-16を `Ptr<UInt16>` で受け取ります。`MessageBoxW` の呼び出し中だけポインタを借用します。戻り値に対応するボタンは `MessageBoxResult.Ok` や `MessageBoxResult.Yes` のようにドットで選択します。

```sh
reml_frontend --no-runtime-phase --emit-mir messagebox.mir.json tests/integration/ffi/inputs/windows/messagebox.reml
```

フロントエンドはWindows x64向けの `@callconv("win64")` と借用契約をMIRに記録します。LLVMバックエンドでは現在 `backend.mir.extern.callconv_unsupported` が返ります。Windows実機での `user32.dll` との接続はFFI作業で追跡します。 採用仕様の実装・検証計画

---

### 2. `struct_passing.reml` - 構造体受け渡し

**目的**: MSVC ABI の 8バイト閾値による `sret`/`byval` 属性検証

**検証項目**:
- 小構造体 (≤8 bytes) → レジスタ渡し (`rax`/`rdx`)
- 大構造体 (>8 bytes) → スタック渡し + `sret` 属性
- 構造体引数 (>8 bytes) → `byval` 属性
- `Rectangle` (16 bytes) の戻り値・引数での lowering

**LLVM IR 期待値**:
```llvm
; 小構造体戻り値 (レジスタ)
define win64cc { i32, i32 } @ffi_get_origin() {
  ; ...
}

; 大構造体戻り値 (sret)
define win64cc void @ffi_get_screen_rect(
  %Rectangle* sret(%Rectangle) align 4 %ret
) {
  ; ...
}

; 大構造体引数 (byval)
define win64cc i32 @ffi_calculate_area(
  %Rectangle* byval(%Rectangle) align 4 %rect
) {
  ; ...
}
```

**コンパイル方法**:
```bash
cargo run --manifest-path compiler/frontend/Cargo.toml --bin remlc -- --emit-ir tests/integration/ffi/inputs/windows/struct_passing.reml
grep -E "(sret|byval)" struct_passing.ll  # 属性確認
```

---

### 3. `ownership_transfer.reml` - 所有権契約

**目的**: parameter/result単位の `borrowed` / `transferred` / `owned` 契約形状の検証

**検証項目**:
- borrowed parameterは呼出し中だけ有効
- transferred parameterは呼出し開始後にcallerから再利用・解放不可
- owned returnはallocator domainとdestructor symbolを必須化
- `reml.ffi-ownership/1` がbackend stub metadataとruntime lifecycle state machineへ伝播

**LLVM IR 期待値**:
```llvm
; transferred: inc_ref 不要
%handle = call win64cc i8* @ffi_allocate_resource(i64 1024)

; borrowed: owner移動なし
%value = call win64cc i32 @ffi_read_resource(i8* %handle)

; transferred: 呼出し開始時にownerがC側へ移る
call win64cc void @ffi_free_resource(i8* %handle)
```

**コンパイル方法**:
```bash
cargo run --manifest-path compiler/frontend/Cargo.toml --bin remlc -- --emit-ir tests/integration/ffi/inputs/windows/ownership_transfer.reml
grep -E "(inc_ref|dec_ref)" ownership_transfer.ll  # 参照カウント確認
```

---

## 検証手順

### Phase 2-3 での使用

1. **コンパイル**:
   ```bash
   cargo build --manifest-path compiler/frontend/Cargo.toml
   ```

2. **IR生成**:
   ```bash
   cargo run --manifest-path compiler/frontend/Cargo.toml --bin remlc -- --emit-ir tests/integration/ffi/inputs/windows/<sample>.reml
   ```

3. **メタデータ確認**:
   ```bash
   grep "reml.bridge" <sample>.ll
   # 期待:
   # !llvm.module.flags = !{!0}
   # !0 = !{i32 1, !"reml.bridge.version", i32 1}
   # !reml.bridge.stubs = !{!1}
   # !1 = !{!"bridge.platform=x86_64-pc-windows-msvc", ...}
   ```

4. **LLVM検証**:
   ```bash
   opt -verify <sample>.ll -S -o <sample>.opt.ll
   llc <sample>.opt.ll -filetype=obj -o <sample>.obj
   ```

5. **監査ログ**:
   ```bash
   cargo run --manifest-path compiler/frontend/Cargo.toml --bin remlc -- --emit-audit tests/integration/ffi/inputs/windows/<sample>.reml
   # AuditEnvelope.metadata.bridge.* を確認
   ```

6. **結果記録**:
   ```bash
   # reports/ffi-windows-summary.md へ追記
   echo "## <sample>.reml" >> reports/ffi-windows-summary.md
   echo "- IR生成: ✅" >> reports/ffi-windows-summary.md
   echo "- CallConv確認: win64 (79)" >> reports/ffi-windows-summary.md
   # ...
   ```

---

## 技術的制約 (Phase 2-3)

### LLVM 16.0.4 使用

- **現状**: MSYS2 LLVM 16.0.4 (MinGW-w64)
- **Target**: `x86_64-w64-windows-gnu`
- **制限**: MSVC ABI完全対応は Phase 3 以降
- **対処**: IR検証はLLVM 16で実施、実行検証は任意

この節は2025-10-19時点のhistorical環境記録です。current contractは以下の仕様・guideを参照してください。

---

## 参照資料

- [std.interop仕様](../../../../../libraries/std/interop/reference.md)
- [Reml FFI handbook](../../../../../docs/guides/ffi/reml-ffi-handbook.md)
- [FFI build integration guide](../../../../../docs/guides/ffi/ffi-build-integration-guide.md)

---

**作成日**: 2025-10-19
**Phase**: 2-3 FFI契約拡張
**環境**: Windows 11 (MSYS2) + LLVM 16.0.4
