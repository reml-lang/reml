# P50 runtime-profile network TCP write / UDP architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

C1では4 APIを既存`reml-profile-net` artifactの追加canonical surfaceとして採用する。草案の既定引数はABI境界で推測せず、`Cancellation`、`UdpOptions`、`Option<Deadline>`を明示引数へ展開する。完全署名は対応するJSON決定と`docs/spec/2-9-std-net.md`を正本とする。

追加型は2つに限定する。`UdpOptions`は利用者構築可能なreadonly record `{ reuse_address: Bool, broadcast: Bool }`、`Datagram`はoperation-generated readonly record `{ bytes: Bytes, peer: SocketAddress }`である。既存`std.net.Datagram`は`SocketAddr`を持つ別identityなので暗黙再利用しない。`UdpSocket`、`TcpStream`、`SocketAddress`、`Bytes`、`NetError`、`Cancellation`、`Deadline`は既存identityを再利用する。

TCP/UDP handleはcall中mutable borrowとし、成功・失敗・取消し・期限切れのすべてでcaller ownerを維持する。TCP writeは0〜16 MiBを許しshort writeを返す。UDP payloadは0〜65,507 bytes、receive limitは1〜65,507とする。`UdpOptions`の2 flagは明示値でありambient defaultをABIに持ち込まない。

canonical providerは4つの`reml_profile_net_*_v1` symbolを所有する。既存`Tcp_u002Ewrite` / `Udp_u002E*`は意味論のsourceであり、profile側の変換・上限・deadline/cancellationを省略するaliasにはしない。C2はmacOS arm64 nativeでartifact import、negative、TCP/UDP loopback、short I/O、owner balance、MIR→LLVM→link→runを固定し、その他targetを未実証のまま昇格しない。
