#!/bin/sh
# 文書内の例を1つの実行ファイルにまとめてコンパイルする。1件ずつでは、件数分のリンクと、
# macOS が新しい実行ファイルの初回起動で行う検査が試験時間を占める。
# この選択肢は安定版では閉じているため、rustdoc のプロセスに限って開く。
for argument in "$@"; do
  if [ "$argument" = "--test" ]; then
    RUSTC_BOOTSTRAP=1 exec rustdoc "$@" -Zunstable-options --merge-doctests=yes
  fi
done
exec rustdoc "$@"
