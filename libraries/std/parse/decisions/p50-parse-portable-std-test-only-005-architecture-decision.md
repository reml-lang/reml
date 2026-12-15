# P50 parse test-only 005 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 決定

8 APIは既存custom LLVM routeとnative providerを再利用し、別identityやfallbackを追加しない。authoring contract ownerを`p50-parse-test-only-005`へ固定し、parser結果と`ParseResult<CstOutput<T>>`はowned、`Str`、profile、parser、configはborrow、`Bool`はcopyとする。

config 3 APIの正準profile型は仕様に存在する`ConfigTriviaProfile`である。従来frontendの制約なしgenericは廃止する。runtimeが受理する`LexProfile`分岐は既存ABI互換として維持するが、この3 APIのauthoring署名へは公開しない。

## 意味境界

- `column`は入力を消費せず、Unicode scalarとCRLFを考慮した現在列を返す。
- comment delimiterは非空とし、`comment_line`は公開署名どおりUnitを返す。nested blockは完全一致するopen/closeだけを数え、unterminated入力を消費済み失敗にする。
- config profileの空・曖昧delimiterは黙示fallbackせず拒否する。lexemeは後置triviaを消費し、symbolはUnitを返す。
- CST 2 APIはparser/input/configを借用し、lossless sourceを含むowned graphを返す。外側結果を解放しても明示保持したast/CstNode/source ownerは生存する。
- immutableなReml `Str`は共有ownerであるため、`run_with_cst_shared`は別の正準API identityを保ちながら同じphysical ABIへ収束できる。

## Target

C2ではdirect runtime success/failure/lifecycleとDarwin arm64 LLVM AOTをfreshに実行する。Wasm full parser provider未接続はfail closedとし、Linux、Windows、JIT、interpreterはnot-auditedを維持する。
