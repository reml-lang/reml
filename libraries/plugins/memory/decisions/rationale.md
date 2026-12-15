# libraries/plugins/memory の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N181 公式資源操作の失敗時の所有権と再試行

2026-12-03 JST 採用。Processプラグインの `wait_with_options` はプロセスハンドルを借用し、`TimedOut` 後も同じハンドルで再待機できる。出力を回収する場合は、読み取り済みの標準出力・標準エラーをそれぞれ上限付きで保持し、再試行後に欠落や重複なく取得できるようにする。 [現行の待機契約](../../process/reference.md#3-プロセス終了待ちと時間制限) [N132の再待機](../../../std/platform/decisions/rationale.md#n132-プロセスハンドルの待機停止回収) [Pythonの `Popen.communicate`](https://docs.python.org/3.14/library/subprocess.html#subprocess.Popen.communicate)

Memoryプラグインの `remap` は `&mut MappedMemory` を受け、成功時に領域の情報を更新する。失敗時は元の領域をそのまま使えるようにする。提供元がこの挙動を保証できない場合は、変更前に `Unsupported` を返す。成功後に領域を参照する場合は、更新済みの領域から参照を取り直す。 [現行の `remap`](../reference.md#6-高レベルユーティリティ) [Linuxの `mremap`](https://man7.org/linux/man-pages/man2/mremap.2.html)

`unmap`・`munmap`・`shared_close` は、成否にかかわらず所有ハンドルを消費する。解放の途中で失敗した場合もランタイムが残る後始末を引き受け、失敗した段階を報告する。再試行は未解放と確認できた資源に限る。別の管理先への所有権移転は成功時に確定し、失敗時は `Err((handle, error))` で元のハンドルを返す。 [Memoryプラグインの解放操作](../reference.md#1-memorycapability-api) N123の終了・移転 [N130の所有権移転](../../../std/platform/decisions/rationale.md#n130-プロセスapiの共通入口と互換アダプター) [Windowsのマッピング解放](https://learn.microsoft.com/en-us/windows/win32/memory/closing-a-file-mapping-object)

反映時には、公開提供元と試験用資源を使って、期限切れ後の再待機と出力の保持、再マッピング拒否後の元の領域の再使用と成功後の参照、所有権移転失敗時のハンドル返却を確認する。解放処理の途中で失敗する場合は、失敗段階の診断と残る後始末の責任を照合し、解放済みの資源が二重に解放されないことを確認する。 F678・F681・F688〜F691・F694の実行台帳
