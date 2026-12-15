# P13-011 Net前半8型 separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判定: 再開を承認する。対象は`Client`、`ClientConfig`、`Datagram`、`HttpError`、`HttpErrorKind`、`HttpMethod`、`NetError`、`NetErrorKind`の8型に限定する。

変更前監査では、仕様とruntimeが共有する`NetErrorKind` 9 tagに対し、authoring contractとfrontendが意味の異なる10 tagを公開していた。またcontractの仕様ownerは不存在の`docs/spec/2-11-std-net.md`を指している。現行contract/frontendの試験は20型・100 constructorとしてPASSするが、これは同じ誤った正本を共有した自己整合であり、仕様・runtimeとの同値性証拠にはならない。

再開後は次を正準判断とする。

- `NetErrorKind`はruntime tag 0〜8と一致する9 constructorを正準closed sumとする。旧7論理constructorは候補履歴から削除せず`compatibility-only` lineageとし、`ConnectionFailed → ConnectionRefused`、`ConnectionClosed → ConnectionReset`、`BindFailed/ListenFailed → InvalidAddress`、`UnsupportedProtocol/IoError/TlsRequired → Unsupported`へ解決する。旧bare/dot/colon綴りは独立tagではなく同一tagのalias metadataとして保持し、次期major reviewまでは除去しない。
- `HttpMethod` 7 tagと`HttpErrorKind` 8 tagは現行spec/runtime順を維持し、ユーザーADT順から独立した明示tagをbackendまで接続する。
- `Client`は暗黙copy禁止のunique opaque handleとする。直接再束縛はmove、scope終了は`reml_std_net_http_client_drop_v1`、use-after-moveと異種handleはstable diagnosticで拒否する。
- `ClientConfig`は利用者構築可能readonly recordとし、client構築時にheader mapを独立所有する。`Datagram`、`HttpError`、`NetError`はoperation-generated readonly recordとし、raw literalによる偽造を拒否する。
- record境界はPT07の型情報に基づく再帰変換を用いる。`Datagram.bytes/peer`、`HttpError.cause`、`NetError.url`のnested ownerはP05-E03 HTTP/UDP証拠へ接続し、入力borrowと出力last-dropを別々に検証する。
- macOS aarch64 native AOTとWasm fail-closedを本sliceのtarget証拠とする。JIT/Linux/Windowsは実行hostまたは対応宣言がなければ理由付き`NOT_AUDITED`とし、自動的にsupportedへ昇格しない。

旧constructor lineageの削除、signature変更、package移動はこの判断に含めない。正準9 tagへの追補と旧7候補の論理解決は理由付きpost-freeze amendmentへ記録し、候補・最終論理・物理・alias metadataを別集計する。

N1実測では、新規6候補を追加して候補1,675件、旧7候補を正準targetへ解決して最終論理1,612件（constructor 200）、旧30 constructor物理面を正準9面へ縮約して物理1,271件となった。旧綴り39件はauthoring contractのalias metadataへ残る。

根拠は`p13-011-net-entry-audit.json`、`docs/spec/2-9-std-net.md`、P05-E03b/E03c lifecycle証跡である。HTMLは生成・閲覧していない。
