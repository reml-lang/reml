# P30-010 platform profile platform 境界 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判定

`P30-010-platform-profile-platform` は separate reopen とする。公開境界台帳と論理カタログは `std.platform` 8 APIを `std.system` 6 APIへ移す `boundary-forwarder` としている一方、現行 [2-15 `std.platform`](../reference.md) は `std.platform.system` を高水準 facade の正準入口として記述している。この不一致を名前だけで解消してはならない。

P30では次だけを閉じる。

- 8 source ID と6 target IDの対応を固定する。POSIX/systemの `spawn` 2面と `wait` 2面は、それぞれ同じ target IDへ収束する。
- `removalAuthorized=false` を維持し、sourceの削除、alias化、targetへの物理surface追加を行わない。
- sourceの現状を分離する。`std.platform.posix.process.spawn` / `wait` はUnix向け custom LLVM と platform-specific Rust providerを持つ。`std.platform.system.process.spawn` / `wait` と env 4面はfrontend-onlyで、backend/runtimeはunsupportedである。
- target 6面は portable-std の logical candidate だけで、physical contract、frontend、backend、runtime、test ownerを持たない `multi-layer-gap` として維持する。
- sourceとtargetのsignature/effect/capability同値性は未確定であり、正準仕様の統合と実装はP50へ送る。特にprocess facadeは `Command` / `SpawnOptions` / `ProcessHandle` / timeoutを使う型付き契約、POSIX sourceは `Str -> Int` / `ProcessHandle -> Int` の薄いABIであり、単純forwardingではない。

## reopen条件

次のいずれかを行う場合は、この判断を再度開く。

- `docs/spec/2-15-std-platform.md` の正準階層を `std.system.*` へ変更する。
- target 6面へ物理contract、frontend binding、execution routeを追加する。
- source互換面をdeprecatedまたは削除可能と判断する。
- process 2組のsignature adapter、error、capability、所有権を実装する。

現時点のclosureは「移行を実装した」ことではなく、「互換sourceの現状と未実装targetを偽装せず、後続P50へ渡せる」ことを意味する。
