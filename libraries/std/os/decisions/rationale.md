# libraries/std/os の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## プロセスの型を `Child` だけにする

2027-01-01 JST 採用。`std.system.process` の `Child` と、`std.platform` の `ProcessHandle` は、どちらも子プロセスを所有し、起動、待機、停止が重なっていた。操作を `std.os.process` にまとめ、型を `Child` だけにする。 [公開プロセスAPI](../reference.md#3-stdosprocess)

`ProcessHandle` だけにあった機能は、次の形で `Child` に足す。

- シグナルを指定した停止は `kill(child, signal)` にする。
- 出力の回収は `spawn_piped` と `wait_output` にする。時間切れの後も同じ `Child` で続けられる。
- 端末からの切り離しは、起動する前に決める性質なので、`Command` の `detach` にする。

型の間の変換、整数で終了状態を返す古い待機、`SpawnOptions`、`WaitOptions` はなくす。下の N132 と N130 のうち、`ProcessHandle` と互換アダプターについての部分はこの判断で置き換える。待機と停止と回収の規則は `Child` に引き継ぐ。

## N132 プロセスハンドルの待機・停止・回収

2026-12-03 JST 採用。低水準の `ProcessHandle` の `wait` は、期限切れ時に `TimedOut` を返し、同じ所有ハンドルで再待機や停止要求ができるようにする。子は期限切れ後も動作を継続できる。`kill` はハンドルを借りて停止を要求し、成功はその要求が受理されたことを表す。同じハンドルで `wait` して終了状態を取得する。 [現行の `ProcessHandle`](../reference.md#3-stdosprocess) [POSIXの `kill`](../reference.md#3-stdosprocess) [標準の `Child` の待機](../reference.md#3-stdosprocess) [Pythonの再待機](https://docs.python.org/3.14/library/subprocess.html#subprocess.Popen.wait)

`drop` は呼び出し側のハンドルの所有権を解放して戻り、子はそのまま動作を継続できる。終了後にOS上の回収操作が必要な環境では、ランタイムが残りの回収責任を引き継ぎ、子の終了後に一度だけ回収する。`drop` は子の終了を待たず、呼び出し側は明示的な `wait` で終了を確認できる。子の停止と回収を処理系にまとめて任せる場合は、明示的に選んだ管理スコープの契約で扱う。 [Rustの `Child`](https://doc.rust-lang.org/std/process/struct.Child.html) [Tokioのバックグラウンド回収](https://docs.rs/tokio/latest/tokio/process/index.html#caveats) [Linuxの `wait`](https://www.man7.org/linux/man-pages/man2/wait.2.html#NOTES) [Windowsの `CloseHandle`](https://learn.microsoft.com/en-us/windows/win32/api/handleapi/nf-handleapi-closehandle) [Windowsの `TerminateProcess`](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-terminateprocess)

反映時には、実子プロセスを使い、待機の成功、期限切れ後の再待機、`kill` 後の待機を対照する。`drop` が子の終了待ちで止まらず、呼び出し側がハンドルを手放した後も子が動作し、自然終了した子を必要な環境でランタイムが一度だけ回収することを確認する。 F503・F511の実行台帳

## N130 プロセスAPIの共通入口と互換アダプター

2026-12-03 JST 採用。通常のプロセスの起動・待機・終了には `std.system.process` を使い、POSIXの直接操作や環境固有の設定・シグナル操作は `std.platform` の入口で扱う。標準の `ExitStatus` では、終了コードを返した場合とシグナルで終了した場合を区別する。旧POSIX入口の整数を引き続き返す互換アダプターは、対象OSで元の待機ステータスの表現を再現できる組み合わせに限り、変換の意味を明記する。 [公開プロセスAPI](../reference.md#3-stdosprocess) [旧入口の移行記録](../reference.md#8-以前の名前からの移行) [Rustの `CommandExt`](https://doc.rust-lang.org/std/os/unix/process/trait.CommandExt.html) [Rustの `ExitStatusExt`](https://doc.rust-lang.org/std/os/unix/process/trait.ExitStatusExt.html) [Pythonの待機ステータス変換](https://docs.python.org/3.14/library/os.html#os.waitstatus_to_exitcode) [Goの `ProcessState.Sys`](https://pkg.go.dev/os#ProcessState.Sys)

互換アダプターは、呼び出し元の戻り値、待機期限、期限切れ後の再試行、停止要求と終了回収の責任を保てる場合に提供する。相対的な待機時間を絶対期限に変換する場合は、待機開始時の単調時計から期限を一度だけ求める。低水準の `kill` はシグナルを送る操作とし、標準の `terminate` は停止後の回収まで行う。低水準の `ProcessHandle` と標準の `Child` の待機・解放は、それぞれN132とN100に従う。 [N132の停止と回収](#n132-プロセスハンドルの待機停止回収) N100の待機と終了状態

ハンドルの変換は成功時にだけ所有権を移し、失敗時は `Err((handle, error))` で元の所有ハンドルを返す。対象環境で再現できない設定や操作は `Unsupported` とし、権限不足と区別する。アダプターを経由する操作にも必要なCapabilityの検査と監査を適用する。 [現行のアダプター契約](../../platform/reference.md#2-操作と契約)

反映時には、POSIX・platform・標準の3入口で非ゼロの終了コード、シグナル終了、期限切れ後の再待機、`drop` 後の回収を対照する。互換変換の成功と拒否、失敗後の所有権、非対応と権限不足の診断、監査も確認する。 F503・F511・F512の実行台帳
