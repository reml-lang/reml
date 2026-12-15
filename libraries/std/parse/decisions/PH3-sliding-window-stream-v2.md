# PH3 sliding-window stream v2 judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判定日時: 2026-08-30 11:03 JST

decision: `pass`

authoritative runs:

- public parity: `PH3-S3.3-FINAL-20260830T113000+0900`
- 1 GiB stream closeout: `PH3-S3.4-FINAL-20260830T113100+0900`
- fixed defensive safety: `PH2-S2.4-20260830T105838+0900`

S3.1–S3.5のcontract、fixture、shared implementation、MIR / native AOT公開経路、performance / retained、固定execution safety、spec / guide同期はすべてpassした。open finding、stale evidence、mandatory omissionは0件である。

v2はv1を置換せず、versioned APIによるopt-in experimental capabilityとする。production認定範囲はfinite literal / take、fixed-width discard repeat、有限最大幅のchoice / `attempt`、bounded recovery、line endingである。未認定plan、必要window超過、session累積step超過はsilent fallbackせずstable failureとなる。

1 GiB logical text / bytesを各3 scheduleで処理し、最大retained 69,545 bytesで8 MiB + 64 KiB ceilingを満たした。公開13 operationはUTF-8 / CRLF split、choice / recovery、absolute span、excerpt 3状態を含めMIR / native AOT stdout differential 0となった。fixed defensive safetyはdeterministic / coverage-guided合計3.6M executionと42 object sanitizerをfinding 0でpassした。

Linux検証と時間依存security closeoutは計画から削除済みであり、pending / deferred laneに残さない。外部reviewも標準gateではない。以後のsource変更は影響phaseで公開parity、bounded-memory、固定時間macOS defensive QAを再認定する。
