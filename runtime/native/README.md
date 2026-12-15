# runtime/native ワークスペース

[ランタイム](../README.md) の C 実装、公開ヘッダー、Capability の拡張と試験を置きます。Rust の実装と合わせて使う場合は [build.rs](../build.rs) からビルドします。

## CMake試験のprovider接続（CMR、2026-10-05）

Native-onlyの試験は`reml_runtime` C archiveを使う。`test_std_time_contract`と
`test_std_collections_containers_contract`は正準のstrong Rust exportも必要とするため、
Darwin/Linux/Windowsでは、同じtargetで生成した現在のRust runtime staticlibを
`REML_RUNTIME_RUST_TEST_ARCHIVE`へ渡せる。
この2試験は指定archiveに組み込まれたNative providerも使用し、別のC archiveを重ねない。
他の試験のprovider、入力、assert、CTest名・登録条件は変えない。

[作業領域の設定](../../dev/storage/README.md)で `REML_WORK_ROOT` を準備する。

```bash
# 現在のRust runtimeをビルドし、リポジトリ規則のartifact整理も実行する。
cargo build --manifest-path runtime/Cargo.toml --lib
cargo xtask clean-artifacts --dry-run
cargo xtask clean-artifacts
work=$(mktemp -d "${REML_WORK_ROOT:?}/runs/reml-native-contracts.XXXXXX")
cmake -S runtime/native -B "$work" \
  -DBUILD_TESTING=ON -DCMAKE_BUILD_TYPE=Debug \
  -DREML_RUNTIME_RUST_TEST_ARCHIVE="$PWD/runtime/target/debug/libreml_runtime.a"
cmake --build "$work" --parallel 1
ctest --test-dir "$work" --output-on-failure
```

archive未指定時は既存のC-only接続を維持する。Rust exportの不足をstubや試験除外で隠さない。
DEBUG試験を有効にする場合は、Native DEBUG計数を含むRust archiveが必要であり、
archive切替によってDEBUG条件を外さない。Darwinはframework、Linuxは同targetの
thread/dl/math/rt/util依存、WindowsはMSVC ABIのシステムライブラリを接続する。

Darwinの全22試験と、同じ移植準備を適用したNative前版/currentの実Linux比較は
各20成功、timeの旧private field順と
I/O decodeの既存assertが各1失敗となった。接続の成立と全試験成功を区別し、
Linuxの元未修正版はGNU関数宣言不足で22未実行だった結果を別保存している。
未完条件と固定library/sourceの証拠は[CMR台帳（移行元の記録）](../../docs/migration/README.md#過去の記録を調べる)で管理する。
下記のPhase 1記録は履歴として保持する。

## 実装状況（2025-10-10）

### 完了した実装
- ✅ ディレクトリ構成の確定（`include/`, `src/`, `tests/`）
- ✅ ランタイム API ヘッダ（`include/reml_runtime.h`）
- ✅ メモリアロケータ（`src/mem_alloc.c`）
  - malloc ベース実装
  - 8 バイト境界自動調整
  - ヘッダ初期化（refcount=1, type_tag）
  - デバッグ支援（アロケーション追跡、二重解放検出）
- ✅ パニックハンドラ（`src/panic.c`）
  - エラーメッセージ出力
  - タイムスタンプ・PID 記録
  - 異常終了処理
- ✅ デバッグユーティリティ（`src/print_i64.c`）
- ✅ 参照カウント実装（`src/refcount.c`）
  - inc_ref / dec_ref 基本操作（単一スレッド、Phase 1）
  - 型別デストラクタディスパッチ（STRING, TUPLE, RECORD, CLOSURE, ADT）
  - 再帰的な子オブジェクト解放
  - デバッグ統計（inc/dec/destroy カウンタ）
- ✅ テストスイート（`tests/test_mem_alloc.c`, `tests/test_refcount.c`, `tests/test_ffi_bridge.c`, `tests/test_os.c`）
  - メモリアロケータ：6 件のテストケース成功
  - 参照カウント：8 件のテストケース成功
  - AddressSanitizer 統合：リーク・ダングリングゼロ
- ✅ ビルドシステム（`Makefile`）
  - macOS SDK 対応
  - デバッグ/リリースビルド切り替え
  - テスト実行自動化

### 次のステップ（Phase 1-5 §4-8）
- [ ] LLVM 連携統合（コンパイラ側からの呼び出し検証）
- [ ] 監査・メトリクス計測に関する補助スクリプトの配置
- [ ] Windows/MSVC 対応や追加 Capability を Phase 2 計画と同期

## ローカル検査

`runtime/native/` で実行します。

```bash
# 基本テスト
make clean && make runtime && make test

# Valgrind 統合テスト（リリースビルドを使用）
for test in build/test_*; do
  valgrind --leak-check=full --error-exitcode=1 "$test"
done

# AddressSanitizer テスト
make clean && DEBUG=1 make runtime && DEBUG=1 make test
```

Valgrind と AddressSanitizer は同時に有効化するとメモリマップが衝突するため、上記のようにビルドを分けて実行してください。

### テスト方針: 一時ファイル作成

`tests/test_os.c` では POSIX 環境で `tmpnam` を使用せず、`mkstemp` により一意なパスを確保したうえで書き込み・読み込みを検証する。
セキュリティ上の理由と macOS での API 非推奨警告を避けるため、同テストは `mkstemp` を標準とする。

## ビルド方法

```bash
# ランタイムライブラリのビルド
make runtime

# テストの実行
make test

# デバッグビルド（AddressSanitizer 有効）
make clean && DEBUG=1 make runtime && DEBUG=1 make test

# クリーン
make clean
```

### PCRE2（正規表現）

正規表現は PCRE2 を必須とします。PCRE2 を標準とは異なる場所に入れている場合:

```bash
PCRE2_PREFIX=/path/to/pcre2 make runtime
```

アプリケーションのリンク時には `-lpcre2-8` が必要です。

### Windows（MSVC ABI）でのビルド

リポジトリのルートでツールチェーンを読み込み、Clang で C ランタイムをビルドする。

```powershell
. .\dev\toolchains\setup-windows-toolchain.ps1 -NoCheck
cmake -S runtime/native -B runtime/native/build -G Ninja `
  '-DCMAKE_C_COMPILER=clang.exe' -DCMAKE_BUILD_TYPE=Debug -DBUILD_TESTING=OFF
cmake --build runtime/native/build
```

Rust ランタイムと CTest も含む手順は [compiler の Windows 手順](../../compiler/README.ja.md#windows-x64msvc) を参照。

`REML_RUNTIME_ENABLE_DEBUG=ON` を指定すると `DEBUG` マクロが定義され、参照カウントとアロケータの統計出力が有効になる。MSVC ビルドでは `VirtualAlloc`/`VirtualFree` によるメモリ管理と Windows API ベースの診断出力を利用する。

## ディレクトリ構成

```
runtime/native/
├── include/
│   ├── reml_runtime.h     # ランタイム API 定義
│   ├── reml_embed.h       # 埋め込み API 定義
│   ├── reml_platform.h    # プラットフォーム判定マクロ
│   ├── reml_atomic.h      # アトミック操作互換レイヤー
│   └── reml_os.h          # ファイル/スレッド抽象化 API
├── src/
│   ├── mem_alloc.c        # メモリアロケータ
│   ├── panic.c            # パニックハンドラ
│   ├── print_i64.c        # デバッグ出力
│   ├── refcount.c         # 参照カウント実装
│   ├── ffi_bridge.c       # FFI ブリッジ補助
│   └── os.c               # Windows/POSIX 共通 OS ラッパー
├── tests/
│   ├── test_mem_alloc.c   # アロケータテスト
│   ├── test_refcount.c    # 参照カウントテスト
│   ├── test_ffi_bridge.c  # FFI ブリッジテスト
│   └── test_os.c          # OS 抽象レイヤーテスト
├── build/                 # ビルド成果物（自動生成）
│   ├── *.o                # オブジェクトファイル
│   ├── libreml_runtime.a  # 静的ライブラリ
│   └── test_*             # テストバイナリ
├── Makefile               # ビルドスクリプト
└── README.md              # このファイル
```
