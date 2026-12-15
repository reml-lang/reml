# プログラム設計を検査・測定・昇格判断へ結ぶ

このガイドは、Reml projectの依存方向、実行結果、限定的な測定、release evidenceをローカルで再現するcurrent workflowを示す。production deploymentや一般性能保証を行う手順ではない。

## 1. Architecture policy

projectのmoduleをlayerへ分類し、許可する方向をpolicyへ書く。

```bash
reml architecture check \
  --policy architecture-policy.json \
  --output json \
  .
```

CIではexit 0だけをpassとする。`architecture.graph.incomplete`をwarningへ降格せず、partial/failed/heuristic file、走査上限、巨大fileを確認する。期限付き例外にはexact module pair、理由、期限を指定する。

## 2. Bounded measurement

correctness oracleを先に固定してから測定する。

```bash
reml measure \
  --scenario session-decision \
  --warmup 1 \
  --samples 5 \
  --expect-exit 0 \
  --report measurement.json \
  -- --engine mir src/main.reml
```

reportのidentityが変わったsampleやoracle不一致を性能値へ混ぜない。p95/p99はsampleが少ない場合にも計算されるが、統計的な一般保証ではない。比較時はhost、binary、source、profile、engine、target、input、warm-up、sample数をそろえる。

## 3. Local release verification

architecture report、measurement report、その他owner evidenceを同じartifact digestへ結ぶ。

```bash
reml release verify promotion-request.json \
  --now-epoch-seconds 1787752800 \
  --output json
```

pass以外は昇格しない。unknownを残す場合はclaim、impact、owner、recheck method、expiry、safe fallbackを記録する。期限切れunknownやwaiverはfailになる。

## 4. Repository fixture

repository内の最小統合例は次で再生成できる。

```bash
node dev/scripts/rpdeh/run_vertical_slice.mjs \
  --output reports/build-artifacts/program-design-evidence/rpdeh-current
```

このfixtureは4 moduleの依存graph、MIR/AOTの限定scenario、measurement、promotion decisionを一つのproject digestへ結ぶ。in-memoryの判断例であり、実network、database、plugin、production service、一般module linkerを証明しない。
