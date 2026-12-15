# Reml の書籍

ここが今後編集する二冊の原稿の入口です。

- [Remlプログラミング](programming/README.md): 15巻。Remlを使ってプログラムを作るための本。
- [Reml コンパイラ・ソースコード完全解説](compiler/README.md): 18巻。Rust実装の処理と契約を追うための本。

『Remlプログラミング』の[作例と検証用の入力](programming/examples/README.md)は、巻別原稿の掲載コードと照合できます。

各書籍の `volumes/` が編集正本です。`book.md` は巻別原稿から生成し、直接編集しません。過去の刊行版と制作・査読の記録は別途保管しています。

巻別原稿を変更したら、対象の合本を再生成し、内部リンクと掲載例を確認してください。

```bash
node dev/books/build.mjs programming --write
node dev/books/build.mjs compiler --write
node dev/books/check.mjs
node dev/book_examples/check.mjs --sync-only
```

内部リンクの検査には Pandoc を使います。実行ファイルを直接指定する場合は `PANDOC` に絶対パスを設定してください。

PDF を一時生成する場合は、作業ディレクトリから `node dev/books/pdf.mjs programming --output "$TMPDIR/programming.pdf"` を実行します。コンパイラの書籍では `programming` を `compiler` に置き換えてください。
