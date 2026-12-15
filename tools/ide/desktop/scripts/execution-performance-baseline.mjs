import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDirectory, "../../../..");
const reml = resolve(repoRoot, "tools/reml/target/debug/reml");
const source = resolve(repoRoot, "compiler/frontend/tests/cli_examples/add.reml");
const exchange = await mkdtemp(join(tmpdir(), "reml-ide-baseline-"));

function runTimed(args) {
  const started = process.hrtime.bigint();
  const result = spawnSync("/usr/bin/time", ["-l", reml, ...args], {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 32 * 1024 * 1024,
  });
  const totalMs = Number(process.hrtime.bigint() - started) / 1e6;
  assert.equal(result.status, 0, result.stderr);
  const rss = result.stderr.match(/(\d+)\s+maximum resident set size/);
  return { total_ms: Number(totalMs.toFixed(3)), peak_rss_bytes: rss ? Number(rss[1]) : null };
}

try {
  const measurements = {};
  for (const engine of ["aot", "llvm_jit", "mir"]) {
    const outcomePath = join(exchange, `${engine}.json`);
    const args = ["run", "--engine", engine, "--profile", "normal", "--outcome", outcomePath];
    if (engine === "llvm_jit") args.push("--capability", "jit", "--jit-isolation", "executor");
    args.push(source);
    const processMeasurement = runTimed(args);
    const outcome = JSON.parse(await readFile(outcomePath, "utf8"));
    measurements[engine] = { ...processMeasurement, stage_timings: outcome.timings };
  }
  const mirTracePath = join(exchange, "mir-trace.json");
  const traceOn = runTimed([
    "run", "--engine", "mir", "--profile", "debug", "--mir-trace", "--outcome", mirTracePath, source,
  ]);
  const traceOffMs = measurements.mir.total_ms;
  const report = {
    schema: "reml.ide.execution-performance-baseline/1",
    measured_at: new Date().toISOString(),
    host: { platform: process.platform, arch: process.arch },
    source,
    measurements,
    mir_trace: {
      off_total_ms: traceOffMs,
      on_total_ms: traceOn.total_ms,
      overhead_ratio: Number((traceOn.total_ms / traceOffMs).toFixed(4)),
      peak_rss_bytes: traceOn.peak_rss_bytes,
    },
  };
  const reportDirectory = resolve(repoRoot, "reports/build-artifacts/ide-execution-engines");
  await mkdir(reportDirectory, { recursive: true });
  await writeFile(join(reportDirectory, "performance-baseline.json"), `${JSON.stringify(report, null, 2)}\n`);
  console.log(`execution baseline: trace_overhead=${report.mir_trace.overhead_ratio}x`);
} finally {
  await rm(exchange, { recursive: true, force: true });
}
