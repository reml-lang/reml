# libraries/std/io の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N81 パスの事前検査とルートを制約したI/O

2026-12-03 JST 採用。パスの構成要素とポリシーを照合する事前検査は、`resolve_under_lexically` のように対象が名前から分かる形にする。個別のシンボリックリンク検査は、調べた対象とその結果を返す診断用の操作とする。 [現行の検査範囲](../../path/reference.md#3-セキュリティヘルパ) [Pythonの表記上の包含](https://docs.python.org/3/library/pathlib.html#pathlib.PurePath.is_relative_to) [Pythonのリンク解決](https://docs.python.org/3/library/pathlib.html#pathlib.Path.resolve)

実際のファイル操作には、`open_under(root, child, options)` のように許可済みのディレクトリハンドルと相対パスを受け取る入口を用意する。ファイルを開く処理の中でルート内に収まるよう解決し、成功時は開いたファイルを返す。経路全体でシンボリックリンクを既定で拒否し、明示的に許可した場合も解決先がルート内に収まるリンクだけをたどる。 [現行のファイル操作](../reference.md#53-filesystem-path操作) [GoのRoot](https://pkg.go.dev/os#Root) [Linuxのopenat2](https://man7.org/linux/man-pages/man2/openat2.2.html)

ルート外、リンク禁止、権限不足、実行環境の未対応は、それぞれ理由を識別できるエラーで返す。要求された制約を実行環境が保証できないときは未対応とする。反映時には、正常な相対パス、経路途中と末尾のリンク、明示許可したルート内リンク、許可設定でも拒否されるルート外、権限不足、制約を提供できない環境を公開経路で確認し、ガイドのファイル操作例を決定した契約に合わせる。 F205〜F207・F210の実行台帳

## N73 ファイルの直接コピー・原子的置換・永続化

2026-12-03 JST 採用。`copy_file` はコピー先への直接コピーであり、途中の失敗では不完全なコピー先が残り得る。`move_path` は同一ファイルシステム内で上書きせずに移動し、移動先が既にある場合と別ファイルシステムへ移動する場合は理由を区別して返す。`atomic_replace` は同一ファイルシステム内で保存先を一度に切り替える。同じ保存先への複数の置き換えが成功した場合は、最後に成立した版が残る。 [現行の変更操作](../reference.md#53-filesystem-path操作) [JavaのFiles.copyとFiles.move](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/nio/file/Files.html#copy(java.nio.file.Path,java.nio.file.Path,java.nio.file.CopyOption...)) [Pythonのos.replace](https://docs.python.org/3/library/os.html#os.replace)

設定保存などのために、`write_atomic` のような専用の入口を用意する。保存先と同じディレクトリの一時ファイルに全量を書き、書き切った後に保存先を原子的に切り替える。原子的な置き換えを提供できない実行環境では、保存先を変更する前に未対応を返す。 [一括書き込みと原子的置換の現行契約](../reference.md#68-移植的stream操作とpath一括write) [QtのQSaveFile](https://doc.qt.io/qt-6/qsavefile.html)

永続化は明示的に選ぶ。指定時は、一時ファイルを同期してから置き換え、切り替え後に保存先の親ディレクトリを同期する。エラーの型で、保存先を変更する前に失敗した場合と、置き換え後の同期に失敗した場合を区別する。後者は、この操作による新版への切り替えが完了し、クラッシュ後も残ることは確認できなかった状態を示す。 [ファイル同期の仕様](../reference.md#5-ファイルストリーム契約) [Linuxのファイル・ディレクトリ同期](https://man7.org/linux/man-pages/man2/fsync.2.html)

反映時には、直接コピーの部分書き込み、移動先の競合と別ファイルシステム、複数の置き換え、書き込み失敗、切り替え前と切り替え後の同期失敗、原子的な置き換えを提供できない環境を公開経路で対照し、保存先に残る版とエラーの型を確認する。 F347・F350・F357の実行台帳

## N74 bufferedの構築に失敗したときのReader所有権

2026-12-03 JST 採用。`buffered(reader, capacity)` は、成功時には `BufferedReader` に、構築時に `Err` を返す場合にはエラー値に、渡された `Reader` の所有権を移す。エラー値から原因の `IoError` と元の `Reader` を取り出せるようにする。返された `Reader` は受け取った時点の状態にあり、有効な `Reader` なら同じ読み取り位置から再試行できる。エラー値をそのまま破棄した場合は、保持する `Reader` を通常の所有権規則で解放する。 [現行の構築時の所有権](../reference.md#63-buffered--read_lineの現行物理abi) [N77の解放規則](#n77-リソースの寿命と解放) [RustのIntoInnerError](https://doc.rust-lang.org/std/io/struct.IntoInnerError.html)

容量は読み取りを行う前に検証する。負数なら `InvalidInput`、1048576バイトを超えるなら `LimitExceeded` を返す。0以上4096バイト未満は4096バイトへ補正する。例えば `-1` の指定で失敗した呼び出し側は、エラー値から `Reader` を取り出し、`4096` を指定して再試行できる。 [現行の容量規則](../reference.md#63-buffered--read_lineの現行物理abi) [Goの容量補正](https://go.dev/src/bufio/bufio.go#L47) [OpenJDKの容量検証](https://github.com/openjdk/jdk/blob/master/src/java.base/share/classes/java/io/BufferedInputStream.java) [CPythonの容量検証](https://github.com/python/cpython/blob/3.14/Modules/_io/bufferedio.c)

反映時には、負数と上限超過のエラー種別、失敗時の読み取り位置、取り出した `Reader` での再試行を公開経路で対照する。成功時とエラー値の破棄時には、それぞれ最終的な所有者から資源が一度だけ解放されることを確認する。 F353の実行台帳

## N77 リソースの寿命と解放

2026-12-02 JST 採用。`with_reader` / `with_writer` から渡されるハンドルは、コールバックのスコープ内だけで使える借用とする。取得したデータは返せる。ハンドルを直接返す場合や、スコープの外で実行できるクロージャに保持させる場合は、持ち出した箇所を型検査で拒否する。 [現行のスコープ付き I/O](../reference.md#65-scoped-readerwriterの現行物理abi)

`with_reader` / `with_writer` ではスコープが解放責任を持つ。正常終了、`Err`、`panic`、協調的な取消しのいずれでも、コールバック内で登録済みの後始末を実行する。その後、取得済みのハンドルを失効させ、クローズを一度だけ試みてから結果や中断を伝える。所有権を持つ `File` の明示的な `Close` は所有権を消費し、成否を `Result` で返す。最後の所有者の `drop` は、明示的に閉じられなかった資源の回収を試みる。 [明示クローズと自動解放の規定](../reference.md#5-ファイルストリーム契約) [取消しとスコープ退出の規定](../reference.md#10-公開mir-scoped-copy-slice)

クローズだけが失敗した場合は、その失敗を返す。本体とクローズが両方失敗した場合は、本体の失敗を主としてクローズの失敗も保持する。`panic` や取消しでは、元の中断理由とクローズの失敗を同じ診断で確認できるようにする。 [D19 の設計判断](../../../plugins/realtime/decisions/rationale.md#d19-defer-の失敗と元の失敗の保持) [一括書き込みの現行の優先順位](../reference.md#68-移植的stream操作とpath一括write)

仕様・処理系への反映時には、データだけを返す例、ハンドルの直接返却とクロージャ経由の持ち出し、明示 `Close` 後の再利用の拒否を確認する。公開実行経路で通常終了、本体の `Err`、クローズ失敗、両方の失敗、`panic`、取消しを対照し、クローズを試みる回数、ハンドルの失効、診断を確認する。 取消しと実ファイル解放の従来の検証

## 試験で差し替える入力元

2026-12-31 JST 保留。`std.io.fs.walk`、チェックサムの一覧、JSON の設定の読み込みと変換、CSV の変換は、実ファイルで試験している。ファイルの代わりに試験用の読み手と書き手を渡す入口は、まだ決めていない。

次のどちらかが起きたら見直す。

- 実ファイルでは作れない失敗（途中までの読み取り、権限の変化など）を、公開 API の試験で確かめる必要が出た。
- `Reader`・`Writer` を引数に取る形へ、これらの操作の署名を変える。
