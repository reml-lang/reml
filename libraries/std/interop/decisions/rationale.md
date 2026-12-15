# libraries/std/interop の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N121 型付きFFIの正準入口とunsafe・実行権限

2026-12-03 JST 採用。通常のFFI呼び出しの正準入口は、Remlの型で引数と戻り値を扱う `std.interop.ffi` とする。動的DSLはCの署名を記述してバインディングを作る入口とし、生成した関数の呼び出しには型付きAPIと同じ検査を適用する。safe coreのバイト列表現はABIを直接扱う用途に用いる。 [現行の高水準API](../reference.md#14-高水準-stdinteropffi--stdinteropresource) [safe coreのABI](../reference.md#23-バインディング生成と-capability-連携) [動的FFI DSL](../reference.md#10-dynamic-ffi初期公開slice)

任意のライブラリを読み込むときや、実際のC関数との一致を確認していない署名を結び付けるときは `unsafe` を要求する。提供元と対象ABI、実際の署名を確認済みで、呼び出しに必要な条件を型や実行時検査で満たすバインディングは、通常の型付きAPIで呼べる。例えば、確認済みの `cos` は `Float` を渡して呼べる。生ポインタの有効期間など、呼び出し側が引き受ける条件が残る操作では `unsafe` を要求する。 N13のC借用の検査と責任 [Rustのunsafe extern](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-extern.html) [JavaのLinker](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/foreign/Linker.html#safety-considerations) [Pythonのctypes](https://docs.python.org/3.14/library/ctypes.html#calling-functions)

ネイティブコードを実行する操作は、入口にかかわらず `ffi` 効果と実行時の `c-ffi` 権限を要求する。権限不足、署名・ABIの未対応、実行環境の未対応は区別し、対象の外部コードを実行する前に理由を返す。 D22の効果・Stage・実行時権限 [現行のunsafeと効果の境界](../reference.md#25-効果タグと-unsafe-境界)

反映時には、同じスカラー関数を型付きAPIと動的DSLから呼ぶ正例、未確認の署名、生ポインタに関する呼び出し側の前提、権限不足、署名・ABIの未対応、実行環境の未対応を公開経路で対照する。作成した署名記述と確認済みバインディングで検査が行われる段階も照合する。 現行の実行記録 F459〜F462・F500の実行台帳

## N122 動的ライブラリと取得済み関数の寿命

2026-12-03 JST 採用。`std.interop.ffi.close(library)` は `DynamicLibrary` の所有値を消費し、そのハンドルからの新規シンボル解決を終了する。取得済みの `ForeignFunction` が残っていても `close` できる。関数はライブラリの所有権を内部で共有し、`close` 後も呼び出せる。実行中の呼び出しは、その終了までライブラリを保持する。 [現行の高水準FFI契約](../reference.md#14-高水準-stdinteropffi--stdinteropresource) [Rustの借用型 `Symbol`](https://docs.rs/libloading/latest/libloading/struct.Library.html#method.get) [Rustの所有型 `Container`](https://docs.rs/dlopen2/latest/dlopen2/wrapper/struct.Container.html) [Javaの `Arena` に結び付くシンボル](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/foreign/SymbolLookup.html)

ライブラリハンドル、取得済みの関数、実行中の呼び出しが持つ参照を含め、Remlが保持する最後の参照がなくなった時点で、対応するOSローダー参照を一度だけ解放する。`close` の成功は新規シンボル解決の終了を表す。ライブラリ本体が実際にアンロードされる時点は、OS側に残る参照や依存関係にも従う。 [現行のローダー所有権](../reference.md#10-dynamic-ffi初期公開slice) [Linuxの `dlclose`](https://www.man7.org/linux/man-pages/man3/dlopen.3.html) [Windowsの `FreeLibrary`](https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-freelibrary)

反映時には、専用の動的ライブラリを使い、新規シンボル解決の終了、`close` 後の取得済み関数の呼び出し、実行中の呼び出しに必要な保持を確認する。最後の保持が消えた時点のローダー参照の解放回数と、OSの実際のアンロードを個別に観測する。macOSのLLVM AOTで、`close` 後に取得済みの `cos` を呼べることは実測済み。 既存の実行記録 F458・F491の実行台帳
