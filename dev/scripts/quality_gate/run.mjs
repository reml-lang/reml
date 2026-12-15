#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const valueAfter = (flag, fallback) => {
  const index = args.indexOf(flag);
  return index >= 0 ? args[index + 1] : fallback;
};
const lane = valueAfter("--lane", "fast");
const thresholdGb = Number(valueAfter("--target-total-gb", "30"));
const cleanupMode = valueAfter("--cleanup", "dry-run");
const dryRun = args.includes("--dry-run");
const allowOverLimit = args.includes("--allow-over-limit");
const generatedAt = new Date().toISOString();

const targetRoots = [
  "compiler/frontend/target",
  "compiler/backend/llvm/target",
  "runtime/target",
  "target",
  "runtime/ffi/target",
  "dev/xtask/target",
  "tools/bindgen/target",
];

const laneCommands = {
  fast: [
    ["node", "dev/scripts/docs_link_integrity/check.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/audit.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/docs_examples.mjs", "--check"],
    ["node", "dev/scripts/api_naming_audit/audit_implementation_surface.mjs", "--refresh-registry", "--check"],
    ["cargo", "xtask", "structure-check"],
    ["cargo", "test", "--manifest-path", "compiler/contracts/Cargo.toml"],
    ["cargo", "test", "--locked", "--manifest-path", "runtime/Cargo.toml", "--features", "wasm_plugin_host", "--test", "abi_symbol_contract", "--test", "plugin_wasm_bridge"],
  ],
  contract: [
    ["node", "dev/scripts/docs_link_integrity/check.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/audit.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/docs_examples.mjs", "--check"],
    ["node", "dev/scripts/api_naming_audit/audit_implementation_surface.mjs", "--refresh-registry", "--check"],
    ["node", "dev/stdlib_api/generate.mjs", "--check"],
    ["node", "dev/scripts/temporary_implementation_audit/audit.mjs", "--check"],
    ["cargo", "xtask", "structure-check"],
    ["cargo", "test", "--locked", "--manifest-path", "runtime/Cargo.toml", "--features", "wasm_plugin_host", "--test", "abi_symbol_contract", "--test", "plugin_registry", "--test", "plugin_wasm_bridge"],
  ],
  full: [
    ["node", "dev/scripts/docs_link_integrity/check.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/audit.mjs", "--check"],
    ["node", "dev/scripts/examples_audit/docs_examples.mjs", "--check"],
    ["node", "dev/scripts/api_naming_audit/audit_implementation_surface.mjs", "--refresh-registry", "--check"],
    ["node", "dev/stdlib_api/generate.mjs", "--check"],
    ["node", "dev/scripts/temporary_implementation_audit/audit.mjs", "--check"],
    ["cargo", "xtask", "structure-check"],
    ["cargo", "test", "--manifest-path", "compiler/frontend/Cargo.toml"],
    ["cargo", "test", "--manifest-path", "compiler/backend/llvm/Cargo.toml"],
    ["cargo", "test", "--manifest-path", "runtime/Cargo.toml"],
    ["cargo", "clippy", "--manifest-path", "compiler/frontend/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
    ["cargo", "clippy", "--manifest-path", "compiler/backend/llvm/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
    ["cargo", "clippy", "--manifest-path", "runtime/Cargo.toml", "--all-targets", "--", "-D", "warnings"],
  ],
};

function directoryBytes(root) {
  if (!fs.existsSync(root)) return 0;
  let total = 0;
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    const file = path.join(root, entry.name);
    if (entry.isDirectory()) total += directoryBytes(file);
    else if (entry.isFile()) total += fs.statSync(file).size;
  }
  return total;
}

function targetSnapshot() {
  const entries = targetRoots.map((relativeRoot) => ({
    root: relativeRoot,
    bytes: directoryBytes(path.join(repositoryRoot, relativeRoot)),
  }));
  return { entries, totalBytes: entries.reduce((sum, entry) => sum + entry.bytes, 0) };
}

function validateSafetyContract() {
  for (const relativeRoot of targetRoots) {
    const resolved = path.resolve(repositoryRoot, relativeRoot);
    if (!resolved.startsWith(`${repositoryRoot}${path.sep}`) || path.basename(resolved) !== "target") {
      throw new Error(`unsafe target root: ${relativeRoot}`);
    }
    if (/(?:^|\/)(?:src|tests|fixtures|examples)(?:\/|$)/.test(relativeRoot)) {
      throw new Error(`source/fixture root must not be cleaned: ${relativeRoot}`);
    }
  }
  if (!Number.isFinite(thresholdGb) || thresholdGb <= 0) throw new Error("target limit must be positive");
  if (!Object.hasOwn(laneCommands, lane)) throw new Error(`unknown lane: ${lane}`);
  if (!new Set(["none", "dry-run", "execute"]).has(cleanupMode)) throw new Error(`unknown cleanup mode: ${cleanupMode}`);
}

function execute(command) {
  const startedAt = Date.now();
  process.stdout.write(`quality-gate: ${command.join(" ")}\n`);
  if (dryRun) return { command, status: "planned", exitCode: null, elapsedMs: 0 };
  const result = spawnSync(command[0], command.slice(1), {
    cwd: repositoryRoot,
    env: process.env,
    stdio: "inherit",
  });
  return {
    command,
    status: result.status === 0 ? "passed" : "failed",
    exitCode: result.status,
    elapsedMs: Date.now() - startedAt,
    spawnError: result.error?.message ?? null,
  };
}

validateSafetyContract();
if (args.includes("--self-test")) {
  process.stdout.write(`${JSON.stringify({ safety: "passed", targetRoots })}\n`);
  process.exit(0);
}

const before = targetSnapshot();
const thresholdBytes = Math.floor(thresholdGb * 1024 * 1024 * 1024);
const overLimitBefore = before.totalBytes > thresholdBytes;
const commandResults = [];
let buildTestStatus = "passed";

if (overLimitBefore && !allowOverLimit) {
  buildTestStatus = "blocked_preflight";
} else {
  for (const command of laneCommands[lane]) {
    const result = execute(command);
    commandResults.push(result);
    if (result.status === "failed") {
      buildTestStatus = "failed";
      break;
    }
  }
  if (dryRun) buildTestStatus = "planned";
}

const retention = process.env.CI
  ? { profile: "ci", runtimeTtlHours: 1, snapshotTtlHours: 1, sweepDays: 3 }
  : { profile: "developer", runtimeTtlHours: 24, snapshotTtlHours: 24, sweepDays: 7 };
let cleanupResult = { status: "skipped", exitCode: null, elapsedMs: 0 };
const afterBuildTest = targetSnapshot();
if (cleanupMode !== "none" && !dryRun) {
  const cleanupCommand = [
    "cargo", "xtask", "clean-artifacts",
    "--target-total-gb", String(thresholdGb),
    "--runtime-ttl", String(retention.runtimeTtlHours),
    "--snapshot-ttl", String(retention.snapshotTtlHours),
    "--sweep-days", String(retention.sweepDays),
  ];
  if (cleanupMode === "dry-run") cleanupCommand.push("--dry-run");
  cleanupResult = execute(cleanupCommand);
}

const after = targetSnapshot();
const report = {
  schemaVersion: "reml.quality-gate/1",
  generatedAt,
  lane,
  thresholdBytes,
  thresholdUnit: "gib",
  preflight: { overLimit: overLimitBefore, allowOverLimit, snapshot: before },
  buildTest: {
    status: buildTestStatus,
    commands: commandResults,
    afterSnapshot: afterBuildTest,
  },
  cleanup: {
    mode: cleanupMode,
    retention,
    ...cleanupResult,
    beforeBytes: afterBuildTest.totalBytes,
    afterBytes: after.totalBytes,
    reducedBytes: Math.max(0, afterBuildTest.totalBytes - after.totalBytes),
  },
  after,
};
const suffix = generatedAt.replace(/[:.]/g, "-");
const reportDir = path.join(repositoryRoot, "reports/build-artifacts/quality-gate");
fs.mkdirSync(reportDir, { recursive: true });
const reportPath = path.join(reportDir, `${suffix}-${lane}.json`);
fs.writeFileSync(reportPath, `${JSON.stringify(report, null, 2)}\n`);
process.stdout.write(`${JSON.stringify({ report: path.relative(repositoryRoot, reportPath), lane, buildTestStatus, cleanupStatus: cleanupResult.status, targetBytes: after.totalBytes })}\n`);

if (buildTestStatus === "blocked_preflight") process.exit(3);
if (buildTestStatus === "failed" || cleanupResult.status === "failed") process.exit(1);
