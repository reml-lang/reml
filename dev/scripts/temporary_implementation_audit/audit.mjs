#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const outputIndex = args.indexOf("--output-dir");
const outputDir = path.resolve(
  repositoryRoot,
  outputIndex >= 0
    ? args[outputIndex + 1]
    : "reports/compiler-temporary-implementation-audit-v2/20260722",
);
const check = args.includes("--check");
const generatedAt = new Date(
  Number(process.env.SOURCE_DATE_EPOCH || Math.floor(Date.now() / 1000)) * 1000,
).toISOString();

const evidence = (file, needle) => ({ file, needle });

const historical = [
  ["A1", "superseded", "高", "runtime/native parse", "固定 unit/NULL だけという旧記述は解消済み。残る stream shim は V2-001 で追跡する", evidence("runtime/native/src/parse_stub.c", "reml_std_parse_eval")],
  ["A2", "resolved", "高", "runtime system process", "起動時に所有した子プロセスをハンドルから待機・停止する",
    evidence("runtime/src/system/process_lane.rs", "child: Arc::new(Mutex::new(child))"),
    evidence("runtime/src/system/process_lane.rs", "wait_for_exit(timeout, || handle.child.lock().unwrap().try_wait())"),
    evidence("runtime/src/system/process_lane.rs", "request_process_stop(&mut handle.borrow().child.lock().unwrap(), signal)")],
  ["A3", "superseded", "高", "runtime system signal", "全操作が固定 RuntimeFailure という旧記述は解消した。send/raise は接続済みで、wait backend 不在は V2-003 の fail-closed 判断へ置換した", evidence("runtime/src/system/signal_lane.rs", "signal wait backend is not available on this runtime")],
  ["A4", "still-open", "高", "runtime system daemon", "Unix daemonize が pid file 書込後に成功し、fork/setsid/chdir/umask を実施しない", evidence("runtime/src/system/daemon_lane.rs", "pub fn daemonize")],
  ["A5", "resolved", "高", "runtime native intrinsics", "reml_match_check は型タグと構造を再帰検証し、invalid shape test がある", evidence("runtime/native/src/intrinsics.c", "reml_match_check_value")],
  ["A6", "resolved", "中", "backend codegen", "Set は lowering 済み、Unknown は null fallback ではなく diagnostic error value を生成する", evidence("compiler/backend/llvm/src/codegen.rs", "emit_literal_diagnostic_error_value")],
  ["A7", "resolved", "中", "backend integration", "旧 compatibility score 偽装と conductor lowering は撤去済み。旧宣言は frontend の廃止診断だけが受け持つ", evidence("compiler/syntax/src/parser/compatibility_syntax.rs", "compat.declaration.conductor")],
  ["A8", "superseded", "中", "runtime native build", "旧ビルド設定は廃止。Rust 実装がない場合に演算子 API は停止し、任意のファイバー監査フックは何もしない",
    evidence("runtime/native/CMakeLists.txt", "src/op_level_stubs.c"),
    evidence("runtime/native/src/op_level_stubs.c", "reml_missing_op_level_provider(\"reml_op_level_add_prefix\")"),
    evidence("runtime/native/src/op_level_stubs.c", "abort();"),
    evidence("runtime/native/src/op_level_stubs.c", "REML_WEAK void reml_std_system_audit_fiber_woken")],
  ["A9", "resolved", "中", "runtime native refcount", "owned string data registry に登録された buffer だけを解放する", evidence("runtime/native/src/refcount.c", "reml_string_take_owned_data")],
  ["A10", "superseded", "低", "frontend CLI", "PoC 表示はなく、runtime practical bridge の限定範囲が明示された。個別 placeholder は別 finding とする", evidence("compiler/frontend/src/bin/reml_frontend/cli_help.rs", "runtime phase が実行される対象")],
  ["A11", "resolved", "低", "runtime parse combinator", "identifier_value が文字列を返し、unit API は deprecated wrapper になった", evidence("libraries/std/parse/src/combinator/mod.rs", "pub fn identifier_value()")],
  ["A12", "resolved", "低", "runtime text bytes", "strict/lenient mode と invalid UTF-8 offset test が追加された", evidence("libraries/std/text/src/bytes.rs", "Utf8ValidationMode::Strict")],
].map(([id, status, historicalSeverity, owner, judgment, ...currentEvidence]) => ({
  id,
  status,
  historicalSeverity,
  owner,
  judgment,
  evidence: currentEvidence,
}));

const findings = [
  {
    id: "V2-001",
    status: "intentional-deferred",
    severity: "high",
    kind: "fixed-not-implemented",
    owner: "runtime parse FFI",
    specImpact: "stable-looking std.parse.stream run_stream/resume が常に診断付き失敗になる",
    recommendation: "Feeder / Continuation ABI と runtime capabilities を接続した変更単位で availability を stable に上げる",
    evidence: [evidence("runtime/src/parse/ffi/stream_runtime.rs", "runtime.capability.unavailable")],
    sourceTest: "present",
  },
  {
    id: "V2-002",
    status: "resolved",
    severity: "high",
    kind: "success-no-op",
    owner: "runtime actor runtime",
    specImpact: "std.concurrency.actor link/monitor が副作用なしで成功し、利用者が監視関係を誤認する",
    recommendation: "公開追加時は separate reopen judgment、仕様 signature、source representative を要求する",
    evidence: [evidence("runtime/src/runtime/std_concurrency_runtime.rs", "actor link is not connected to supervision state")],
    sourceTest: "present",
  },
  {
    id: "V2-003",
    status: "resolved",
    severity: "medium",
    kind: "partial-fixed-unsupported",
    owner: "runtime system signal",
    specImpact: "signal wait が sentinel 0 以外を常に Unsupported とする",
    recommendation: "実装追加時は OS signal mask / wait backend と timeout test を同時に接続する",
    evidence: [evidence("runtime/src/system/signal_lane.rs", "signal wait backend is not available on this runtime")],
    sourceTest: "present",
  },
  {
    id: "V2-004",
    status: "resolved",
    severity: "high",
    kind: "success-without-required-effect",
    owner: "runtime system daemon",
    specImpact: "Unix daemonize が daemon 化処理なしで成功する",
    recommendation: "完全実装時は別 process harness で detach/session 契約を検証する",
    evidence: [evidence("runtime/src/system/daemon_lane.rs", "process detach 契約が接続されるまで利用できません")],
    sourceTest: "present",
  },
  {
    id: "V2-005",
    status: "resolved",
    severity: "medium",
    kind: "retired-feature-removed",
    owner: "compiler/frontend retirement diagnostic",
    specImpact: "旧 conductor 宣言は全 profile で実行不能であり、backend lowering を持たない",
    recommendation: "型付き実行計画を正準経路として維持し、専用 lowering を再導入しない",
    evidence: [evidence("compiler/syntax/src/parser/compatibility_syntax.rs", "compat.declaration.conductor")],
    sourceTest: "present",
  },
  {
    id: "V2-006",
    status: "resolved",
    severity: "medium",
    kind: "feature-contract-gap",
    owner: "compiler/backend LLVM FFI lowering",
    specImpact: "variadic FFI の stub plan を記録するが正式 lowering 方針が未確定",
    recommendation: "ABI lowering 実装時に publish-blocking diagnostic を対応 target test で解除する",
    evidence: [evidence("compiler/backend/llvm/src/codegen.rs", "backend.ffi.variadic.unsupported")],
    sourceTest: "present",
  },
];

const allRecords = [...historical, ...findings];
const evidenceFailures = [];
for (const record of allRecords) {
  for (const item of record.evidence) {
    const absolute = path.join(repositoryRoot, item.file);
    if (!fs.existsSync(absolute)) {
      evidenceFailures.push(`${record.id}: missing file ${item.file}`);
      continue;
    }
    if (!fs.readFileSync(absolute, "utf8").includes(item.needle)) {
      evidenceFailures.push(`${record.id}: missing evidence ${item.file}: ${item.needle}`);
    }
  }
}

const countBy = (records, key) => records.reduce((counts, record) => {
  const value = record[key];
  counts[value] = (counts[value] || 0) + 1;
  return counts;
}, {});

const report = {
  schemaVersion: "reml.temporary-implementation-audit/2",
  generatedAt,
  policy: {
    historicalStatuses: ["resolved", "still-open", "superseded", "intentional-deferred"],
    sourceTestStatuses: ["present", "missing", "characterization-only", "not-applicable"],
    evidenceMustExist: true,
  },
  counts: {
    historical: historical.length,
    historicalByStatus: countBy(historical, "status"),
    currentFindings: findings.length,
    currentOpen: findings.filter((finding) => finding.status === "open").length,
    findingsByStatus: countBy(findings, "status"),
    findingsBySeverity: countBy(findings, "severity"),
    evidenceFailures: evidenceFailures.length,
  },
  historical,
  findings,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(
  path.join(outputDir, "audit-v2.json"),
  `${JSON.stringify(report, null, 2)}\n`,
);
process.stdout.write(`${JSON.stringify(report.counts)}\n`);

if (check && evidenceFailures.length > 0) {
  process.stderr.write(`${evidenceFailures.join("\n")}\n`);
  process.exitCode = 1;
}
