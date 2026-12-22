# libpathwatch

パスが指すファイルやフォルダの変化を知らせる小さな C17 ライブラリです。macOS（kqueue）と Windows に対応します。Windows では監視対象を開いたままにせず、`pathwatch_read` を呼ぶたびにパスの状態を比べます（開いたままにすると、上の階層のフォルダの名前を変えられなくなるため）。このとき `pathwatch_descriptor` は -1 で、ホストが定期的に `pathwatch_read` を呼びます。以下の記述子と待ち方の説明は macOS のものです。

- 監視は inode ではなくパスに追随します。名前の付け替えによる置換（多くのエディタや Git の保存方法）や、削除後の再作成の後も同じ監視が使えます。
- スレッドもイベントループも持ちません。`pathwatch_descriptor` が読み取り可能になったら `pathwatch_read` を呼びます。定期確認はしません。
- フォルダの監視は、項目の追加・削除・名前の変更を知らせます。中のファイルの内容変更は知らせません。
- 親フォルダより上の階層の移動や削除は検知しません。
- 監視するパスと親フォルダごとにファイル記述子を一つ使います（同じパスは共有）。大きな木全体の監視には向きません。

```c
pathwatch *watcher;
pathwatch_id id;
pathwatch_create(&watcher);
pathwatch_add(watcher, "notes.txt", &id);
/* pathwatch_descriptor(watcher) が読み取り可能になったら */
pathwatch_event events[8];
size_t count = pathwatch_read(watcher, events, 8);
pathwatch_destroy(watcher);
```

## ビルドと試験

```bash
cmake -S . -B build && cmake --build build && ctest --test-dir build --output-on-failure
```

利用側は `find_package(pathwatch CONFIG REQUIRED)` の後、`pathwatch::pathwatch` をリンクします。

## ライセンス

自作部分には [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) を選べます。第三者の提供物にはそれぞれの条件が適用されます。[適用範囲](LICENSE)
