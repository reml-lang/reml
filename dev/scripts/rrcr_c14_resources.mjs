#!/usr/bin/env node

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";

const repository = path.resolve(import.meta.dirname, "../..");
const reportPath = path.resolve(repository, process.argv[2]
  ?? "reports/build-artifacts/reml-rust-compiler-reliability/c14-resources.json");
const workspace = fs.mkdtempSync(path.join(os.tmpdir(), "rrcr-c14-"));
const frontend = path.join(repository, "compiler/frontend/target/debug/reml_frontend");
const backend = path.join(repository, "compiler/backend/llvm/target/debug/reml_backend");
const interpreter = path.join(repository, "compiler/interpreter/target/debug/reml_mir_run");

function timed(stage, program, args, cwd = repository, expectedStatus = 0) {
  const started = process.hrtime.bigint();
  const result = spawnSync("/usr/bin/time", ["-l", program, ...args], {
    cwd,
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
  });
  const elapsedMs = Number(process.hrtime.bigint() - started) / 1_000_000;
  const rss = result.stderr.match(/(\d+)\s+maximum resident set size/);
  if (result.status !== expectedStatus) {
    throw new Error(`${stage} failed (${result.status}):\n${result.stdout}\n${result.stderr}`);
  }
  return {
    stage,
    elapsed_ms: Math.round(elapsedMs * 1000) / 1000,
    peak_rss_bytes: rss ? Number(rss[1]) : null,
    diagnostic_codes: [...result.stderr.matchAll(/\b([a-z][a-z0-9_]*(?:\.[a-z0-9_]+){2,})\s*:/g)]
      .map((match) => match[1]),
  };
}

function sourceWithLines(lineCount) {
  const comments = Array.from(
    { length: Math.max(0, lineCount - 2) },
    (_, index) => `// deterministic source line ${index}`,
  );
  return [`module Main`, ...comments, "fn main() -> Int { 0 }", ""].join("\n");
}

function measureSource(lineCount) {
  const root = path.join(workspace, `source-${lineCount}`);
  fs.mkdirSync(root);
  const source = path.join(root, "main.reml");
  const mir = path.join(root, "module.mir.json");
  const llvm = path.join(root, "module.ll");
  fs.writeFileSync(source, sourceWithLines(lineCount));
  const stages = [
    timed("frontend", frontend, ["--output", "human", "--emit-mir", mir, source]),
    timed("llvm_codegen", backend, ["--mir", mir, "--emit-llvm", llvm, "--target", "native", "--opt-level", "0"]),
    timed("mir_execute", interpreter, [mir, "main", "--wall-time-ms", "10000"]),
  ];
  const document = JSON.parse(fs.readFileSync(mir, "utf8"));
  return {
    line_count: lineCount,
    source_bytes: fs.statSync(source).size,
    mir_bytes: fs.statSync(mir).size,
    ast_node_proxy: document.functions.reduce((sum, item) => sum + (item.exprs?.length ?? 0), 0),
    stages,
  };
}

function measureModules(moduleCount) {
  const root = path.join(workspace, `modules-${moduleCount}`);
  fs.mkdirSync(root);
  const sources = [];
  for (let index = 0; index < moduleCount; index += 1) {
    const name = index === 0 ? "Main" : `Module${index}`;
    const source = path.join(root, `${name}.reml`);
    if (index === 0) {
      fs.writeFileSync(source, `module Main\nuse root.Module1 as Next\nfn main() -> Int { Next::value() - ${moduleCount - 1} }\n`);
    } else if (index + 1 < moduleCount) {
      fs.writeFileSync(source, `module ${name}\nuse root.Module${index + 1} as Next\npub fn value() -> Int { 1 + Next::value() }\n`);
    } else {
      fs.writeFileSync(source, `module ${name}\npub fn value() -> Int { 1 }\n`);
    }
    sources.push(source);
  }
  const mir = path.join(root, "module.mir.json");
  const args = ["--output", "human", "--emit-mir", mir];
  for (const source of sources.slice(1)) args.push("--source-module", source);
  args.push(sources[0]);
  const frontendResult = timed("frontend", frontend, args);
  const executionResult = timed("mir_execute", interpreter, [mir, "main", "--wall-time-ms", "10000"]);
  const resourceProbe = moduleCount === 100
    ? timed(
      "mir_depth_limit",
      interpreter,
      [mir, "main", "--max-call-depth", "32", "--wall-time-ms", "10000"],
      repository,
      1,
    )
    : null;
  const rerun = moduleCount === 100
    ? timed("mir_after_failure", interpreter, [mir, "main", "--wall-time-ms", "10000"])
    : null;
  return {
    module_count: moduleCount,
    stages: [frontendResult, executionResult, resourceProbe, rerun].filter(Boolean),
  };
}

const budgets = {
  source: {
    1000: { frontend_ms: 2_000, llvm_codegen_ms: 1_000, mir_execute_ms: 1_000, rss_bytes: 134_217_728 },
    10000: { frontend_ms: 2_000, llvm_codegen_ms: 1_000, mir_execute_ms: 1_000, rss_bytes: 134_217_728 },
    100000: { frontend_ms: 5_000, llvm_codegen_ms: 3_000, mir_execute_ms: 1_000, rss_bytes: 134_217_728 },
  },
  modules: {
    2: { frontend_ms: 5_000, mir_execute_ms: 1_000, rss_bytes: 268_435_456 },
    10: { frontend_ms: 20_000, mir_execute_ms: 1_000, rss_bytes: 268_435_456 },
    100: { frontend_ms: 180_000, mir_execute_ms: 1_000, rss_bytes: 268_435_456 },
  },
};

function withinBudgets(report) {
  const stage = (item, name) => item.stages.find((candidate) => candidate.stage === name);
  return report.source_scales.every((item) => {
    const limit = budgets.source[item.line_count];
    return stage(item, "frontend").elapsed_ms <= limit.frontend_ms
      && stage(item, "llvm_codegen").elapsed_ms <= limit.llvm_codegen_ms
      && stage(item, "mir_execute").elapsed_ms <= limit.mir_execute_ms
      && item.stages.every((sample) => sample.peak_rss_bytes <= limit.rss_bytes);
  }) && report.module_scales.every((item) => {
    const limit = budgets.modules[item.module_count];
    return stage(item, "frontend").elapsed_ms <= limit.frontend_ms
      && stage(item, "mir_execute").elapsed_ms <= limit.mir_execute_ms
      && item.stages.every((sample) => sample.peak_rss_bytes <= limit.rss_bytes)
      && (item.module_count !== 100
        || stage(item, "mir_depth_limit").diagnostic_codes.includes("execution.mir.budget_exhausted"));
  });
}

try {
  const report = {
    schema: "rrcr.c14.resources/1",
    generated_at: new Date().toISOString(),
    host: `${os.platform()}-${os.arch()}`,
    profile: "debug-o0-cold",
    budgets,
    source_scales: [1_000, 10_000, 100_000].map(measureSource),
    module_scales: [2, 10, 100].map(measureModules),
  };
  report.passed = withinBudgets(report);
  fs.mkdirSync(path.dirname(reportPath), { recursive: true });
  fs.writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write(`${JSON.stringify(report)}\n`);
  if (!report.passed) process.exitCode = 1;
} finally {
  fs.rmSync(workspace, { recursive: true, force: true });
}
