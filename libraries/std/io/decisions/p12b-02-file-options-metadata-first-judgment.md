# P12B-02 FileOptions / FileMetadata 初回判断

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-04  
状態: **確定・実装済み（formal closure gate待ち）**

## 結論

`std.io.FileOptions`は利用者がrecord literalで構築できるimmutable readonly record、`std.io.FileMetadata`は`metadata`等のoperationだけが生成でき、fieldを読み取れるnominal readonly snapshot recordとする。同じ「record-readonly」表記でconstruction authorityを曖昧にしない。

`FileOptions`の公開fieldは`append: Bool`、`truncate: Bool`、`permissions: Option<Permissions>`、`FileMetadata`は`size: UInt`、`created: Option<Timestamp>`、`modified: Option<Timestamp>`、`permissions: Permissions`へ固定する。Rust内部の`read`、`write`、`create`、`create_new`、`readonly`、`is_dir`、`accessed_at`は正準公開fieldにしない。

## 公開型欠落の判断

仕様が両recordから参照する`std.io.Permissions`は、正準候補manifest、物理manifest、frontend宣言、型意味論台帳のすべてから欠落している。`FileOptions`を利用者構築可能にするうえで不可欠なため、P12B-02のpost-freeze surface gap correctionとして1型をadditiveに追補する。

`Permissions`は`unix_mode: Option<UInt>`、`windows_attributes: Option<UInt>`を持つ利用者構築可能なimmutable readonly recordとする。草案の`UnixMode` / `WindowsAttributes`は独立producerも検証constructorもなく、単なる`UInt` aliasを増やしても安全性が増えないため公開型として追補しない。仕様を`UInt`へ明示的に収束する。

## 不変条件とfail-closed境界

- `append && truncate`は矛盾として、filesystem side effectより前に拒否する。
- Unixでは`unix_mode`をpermission bit subsetへ正規化し、file-type bitを公開しない。Windows属性をUnixで、Unix modeをWindowsでsilent ignoreしてはならない。
- `FileMetadata.size`は非負の`UInt`であり、未提供時刻は`None`とする。epoch 0へ置換しない。
- `Permissions`と`Timestamp`の子ownerはaggregateが保持する。物理field順やRust/C layoutは公開しない。
- `Timestamp` carrierと実時刻供給はP12cの既存ownerを維持する。P12B-02だけでnull timestamp providerをsupported timestamp実装へ見せない。

## provider境界

`std.io.metadata`は現行native direct providerを持つが、4-field record graph、nested owner、permission subset、failure cleanupを再検証する。`std.io.create`は`FileOptions`型が完成してもcanonical provider未接続のため`Unsupported`を維持する。Rust facadeの`FileOptions` / `FileMetadata`実測をLLVM、JIT、Windows、WASIへ外挿しない。

## 実装順

1. `Permissions` 1型のpost-freeze判断、物理manifest、release baselineを理由付きで追補する。
2. io declarationとsemantic authoringを3 recordへ収束し、`FileMetadata`をfrontend nominal readonly扱いにする。
3. runtimeのUnix mode差（Rust full `st_mode`対native `0777`）と異target fieldのsilent ignoreを修正する。
4. frontend構築権限、metadata provider record graph、native DEBUG、target matrixを検証する。
5. 共通slice closure gate後に3型を`complete / input-ready`へ同期する。

HTMLはCodexアプリ内ブラウザで開かず、browser runtime auditは実施しない。
