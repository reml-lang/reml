# libraries/plugins/hardware の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N183 CPUカウンターの単位と精密タイマーの終了・復元

2026-12-03 JST 採用。通常の経過時間は `std.time.instant_now()` で取得した単調時計の時刻点から `Duration` として測る。Hardwareプラグインの `rdtsc`・`rdtscp` は生のTSCティックを返す。ナノ秒への換算やCPUをまたぐ比較は、提供元が条件を保証できる場合に限る。対応するCPU・OS・仮想環境、読み取り順序、`rdtscp` の補助値の意味を明記し、未対応と権限不足を区別する。 [N53の単調時計](../../../std/time/decisions/rationale.md#n53-日時と単調時計の型と取得api) [Hardwareの現行ドラフト](../reference.md#1-hardwarecapability-api) [Rustの `Instant`](https://doc.rust-lang.org/std/time/struct.Instant.html) [Windowsの高精度計測](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps#direct-tsc-usage) [Intelの命令仕様](https://cdrdv2-public.intel.com/774492/325383-sdm-vol-2abcd.pdf#page=1285)

RealTimeプラグインの精密タイマーは単調時計で期限を判定し、予定時刻と実際のハンドラー開始時刻を同じ時計の `Instant` で返す。`sleep_precise` は実測の `Duration` を返す。期間のナノ秒表現、実際の時計の分解能、実行が遅れ得る条件を区別して示す。 [RealTimeの現行ドラフト](../../realtime/reference.md#1-realtimecapability-api) [Linuxの待機仕様](https://man7.org/linux/man-pages/man2/clock_nanosleep.2.html#NOTES)

`cancel_timer` の成功時点で、まだ始まっていないハンドラーの実行を止める。終了待ちの成功は、実行中だったハンドラーの終了と、タイマーが保持していた参照の解放まで済んだことを示す。ハンドラー自身からの取消し要求は許可し、自分自身の終了待ちはエラーにする。 N28の取消しと終了待ち [Apple Dispatchの取消し](https://developer.apple.com/documentation/dispatch/dispatchsourceprotocol/cancel%28%29) [.NETの `DisposeAsync`](https://learn.microsoft.com/en-us/dotnet/api/system.threading.timer.disposeasync?view=net-10.0)

スケジューリング設定の一時変更では復元に必要な元の状態を保持し、正常終了・エラー・取消しで処理範囲を抜けるときに、変更したOSスレッドの設定を復元する。本体と復元がともに失敗した場合は、D19に沿い本体の失敗を主として復元の失敗も残す。 [D19の失敗の保持](../../realtime/decisions/rationale.md#d19-defer-の失敗と元の失敗の保持) [POSIXスレッドの設定API](https://man7.org/linux/man-pages/man3/pthread_setschedparam.3.html)

反映時には提供元ごとの対応環境と必要な権限を確定し、カウンターの比較条件、単調時計上の予定時刻と実際の開始時刻、待機の実測値を確認する。ハンドラー開始前と実行中の取消し、終了待ちと参照解放、自分自身の終了待ちの拒否、設定の復元および本体と復元の複合失敗を対照する。 F707・F710・F713〜F717の実行台帳
