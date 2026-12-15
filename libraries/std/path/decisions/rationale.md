# libraries/std/path の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N82 PathとPathBufのPOSIX・Windows形式

2026-12-03 JST 採用。`Path` と `PathBuf` は、構築時に決めた `Posix` または `Windows` の形式を保持する。ローカルパスは `parse(text)` で構築し、`Native` は構築時に実行環境の具体的な形式へ解決する。他OS向けのパスは `parse_with_style(text, style)` のような明示入口で構築できるようにする。絶対パス判定や字句正規化は、値に保存した形式に従う。字句操作で得るパスも元の形式を保持する。 [現行の正準操作と文字列入口](../reference.md#21-正準字句操作と互換入口) [PythonのPurePath](https://docs.python.org/3/library/pathlib.html#pure-paths) [Node.jsのWindows・POSIX操作](https://nodejs.org/api/path.html#windows-vs-posix) [RustのPath](https://doc.rust-lang.org/std/path/index.html)

相対化など二つのパスを組み合わせる操作では形式の一致を検査し、不一致は理由を含むエラーで返す。ファイルを開くなどのローカルI/Oに渡されたパスが実行環境の形式と一致しない場合も、ファイルへのアクセス前に形式不一致を返す。例えば `C:/Pictures` は、macOS上でもWindows形式で構築すれば絶対パス、POSIX形式で構築すれば相対パスとなる。 [現行の相対化と構築の契約](../reference.md#5-補助-api) 文字列APIの実測結果

反映時には、同じ文字列のPOSIX・Windows両形式での構築、字句操作を経た形式の保持、`Native` の解決、異なる形式を渡した組み合わせ操作、ローカルI/Oの事前拒否を公開経路で対照する。既存の明示形式付き文字列APIと、構築済みのパスに対する操作の結果も照合する。 F200・F204の実行台帳

## N84 existsの欠落と確認失敗

2026-12-03 JST 採用。公開 `exists(path: Path)` は `Result<Bool, IoError>` を返す。対象が存在すると確認できた場合は `Ok(true)`、対象が欠落していると確認できた場合は `Ok(false)` とする。権限不足は `PermissionDenied`、不正なパス値や実行環境と異なるパス形式は `InvalidInput`、存在確認を提供しない実行環境は `UnsupportedPlatform` を持つ `Err` で返す。例えば `let present = try exists(path)` で確認失敗を伝播し、確認結果を真偽値として使える。 [現行のexists](../reference.md#5-補助-api) [N82の形式保持](#n82-pathとpathbufのposixwindows形式) [Rustのfs::exists](https://doc.rust-lang.org/std/fs/fn.exists.html) [PythonのPath.exists](https://docs.python.org/3.14/library/pathlib.html#pathlib.Path.exists)

シンボリックリンクは `metadata` と同じく参照先の存在を調べる。参照先の欠落を確認できた場合は `Ok(false)`、権限不足などで確認できなかった場合は `Err` とする。 [metadataのリンク規則](../../io/reference.md#53-filesystem-path操作)

反映時には、ファイルとディレクトリの存在、欠落、リンク先の存在と欠落、権限不足、不正なパス値、実行環境との形式不一致、環境の未対応を公開経路で対照する。 F203・F209の実行台帳

## N85 relative_toの相対パス保証

2026-12-03 JST 採用。公開 `relative_to(base: Path, target: Path) -> Result<Path, PathError>` は、`base` を基準ディレクトリとする相対パスを成功値として返す。字句上同じ位置を表す入力からは `.` を返す。N82で構築時に保持した形式で字句計算を行い、計算には二つのパス値を使う。 [N82の形式保持](#n82-pathとpathbufのposixwindows形式) [現行の補助関数](../reference.md#5-補助-api) [GoのRel](https://pkg.go.dev/path/filepath#Rel)

同じ形式で同じルートの絶対パス同士は、必要に応じて `..` を含む相対パスを返す。相対パス同士は共通の起点からの指定として扱う。POSIXとWindowsの形式不一致、ドライブや共有などのルート不一致、絶対・相対の混在、現在の作業ディレクトリなどの追加情報が必要な場合は、それぞれ理由を示す `PathError` を返す。ルート不一致で絶対パスを代用できる用途では、呼び出し側が目的地の絶対パスを選べる。 [Pythonのrelative_to](https://docs.python.org/3/library/pathlib.html#pathlib.PurePath.relative_to) [.NETのGetRelativePath](https://learn.microsoft.com/en-us/dotnet/api/system.io.path.getrelativepath?view=net-10.0)

反映時には、同一パス、同一ルートの兄弟、異なるドライブ・共有、共通の起点を持つ相対パス、絶対・相対の混在、形式不一致、追加の基準が必要な入力を公開経路で対照する。 C71の公開範囲の確認 F208の実行台帳

## N83 パスの値比較・字句正規化・実体の比較

2026-12-03 JST 採用。同じ型の `Path` 同士または `PathBuf` 同士の `==` は、保持する形式と表記の両方が一致するとき `true` を返す。表記は保存されたUnicodeスカラ値の列を比べ、大文字・小文字やUnicodeの表記の差も区別する。同じ `a/b` でも `Posix` と `Windows` で構築した値は異なる。パスのハッシュを提供する場合は、等値比較と同じ形式・表記の組に基づける。 [現行の値比較](../reference.md#8-値グラフと所有権) [N82の形式保持](#n82-pathとpathbufのposixwindows形式) D05の文字列比較 [Pythonの形式付き比較](https://docs.python.org/3/library/pathlib.html#general-properties)

表記の揺れを吸収する場合は、同じ形式で `normalize_lexically` を明示してから `==` で比較する。例えば `a//./b` と `a/b` の保存された表記は異なり、字句正規化後は一致する。 [字句正規化の仕様](../reference.md#21-正準字句操作と互換入口) 公開経路での実測 [Goの字句正規化](https://pkg.go.dev/path/filepath#Clean)

実際に同じファイルを指すかは、`std.io.fs.same_file` のような専用のI/O操作で判定する。シンボリックリンクは参照先を調べ、別名のハードリンクを含めて同じ実体なら `Ok(true)`、異なる実体なら `Ok(false)` を返す。同じ表記の入力でも参照先を確認し、ファイルがない、権限がないなどで判定できない場合は `Err(IoError)` を返す。 [現行のファイル操作](../../io/reference.md#53-filesystem-path操作) [PythonのPath.samefile](https://docs.python.org/3/library/pathlib.html#pathlib.Path.samefile) [Goのos.SameFile](https://pkg.go.dev/os#SameFile)

反映時には、同一表記と異なる形式、大文字・小文字とUnicode表記の差、正規化前後の比較、リンクが指す同じ実体、別実体、欠落と権限不足を公開経路で対照する。ハッシュを提供する場合は、等しい値が同じハッシュになることも確認する。
