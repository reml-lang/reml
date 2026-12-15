#!/usr/bin/env node

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const manifestPath = path.join(repoRoot, "tests/integration/language/inputs/manifest.json");
const sourceRoot = path.join(repoRoot, "tests/integration/language/inputs/reml");
const args = process.argv.slice(2);
const collect = args.includes("--collect");
const checkOnly = args.includes("--check-manifest") || !collect;
const outputIndex = args.indexOf("--output-dir");
const outputRoot = path.resolve(
  repoRoot,
  outputIndex >= 0
    ? args[outputIndex + 1]
    : "reports/build-artifacts/language-impl-samples/phase0-20260803",
);
const executionIndex = args.indexOf("--execution-bin");
const executionBin = path.resolve(
  repoRoot,
  executionIndex >= 0
    ? args[executionIndex + 1]
    : "tools/reml/target/debug/reml",
);

function fail(message) {
  console.error(message);
  process.exit(1);
}

function unique(values) {
  return [...new Set(values)].sort();
}

function validateManifest(manifest) {
  const errors = [];
  if (manifest.schema_version !== 1) errors.push("schema_version must be 1");
  if (manifest.suite !== "language_impl_samples") errors.push("suite must be language_impl_samples");
  if (manifest.golden_update_policy !== "review_required") {
    errors.push("golden_update_policy must be review_required");
  }
  if (!Array.isArray(manifest.entries) || manifest.entries.length !== 33) {
    errors.push(`entries must contain exactly 33 items (actual=${manifest.entries?.length ?? "missing"})`);
  }

  const actualSources = fs.readdirSync(sourceRoot)
    .filter((name) => name.endsWith(".reml"))
    .map((name) => `tests/integration/language/inputs/reml/${name}`)
    .sort();
  const ids = new Set();
  const sources = new Set();
  const workPackages = new Set();
  const statusValues = new Set(["aot_executed", "frontend_failed", "backend_failed", "link_failed"]);
  const engineValues = new Set(["required", "deferred", "unsupported"]);
  const maturityValues = new Set(["L0", "L1", "L2", "L3", "L4", "L5", "L6"]);
  const roles = new Set(["probe", "processor", "integration"]);

  for (const [index, entry] of (manifest.entries ?? []).entries()) {
    const prefix = `entries[${index}]`;
    if (!/^[a-z][a-z0-9_]*$/.test(entry.id ?? "")) errors.push(`${prefix}.id is invalid`);
    if (ids.has(entry.id)) errors.push(`${prefix}.id is duplicated: ${entry.id}`);
    ids.add(entry.id);
    if (!actualSources.includes(entry.source)) errors.push(`${prefix}.source is missing: ${entry.source}`);
    if (sources.has(entry.source)) errors.push(`${prefix}.source is duplicated: ${entry.source}`);
    sources.add(entry.source);
    if (!roles.has(entry.role)) errors.push(`${prefix}.role is invalid`);
    if (!entry.purpose) errors.push(`${prefix}.purpose is required`);
    if (entry.driver !== null && !fs.existsSync(path.join(repoRoot, entry.driver))) {
      errors.push(`${prefix}.driver is missing: ${entry.driver}`);
    }
    if (!Array.isArray(entry.dependencies) || !Array.isArray(entry.fixtures)) {
      errors.push(`${prefix}.dependencies and fixtures must be arrays`);
    }
    if (typeof entry.experimental_effects !== "boolean") {
      errors.push(`${prefix}.experimental_effects must be a boolean`);
    }
    if (!/^W[0-5]-[0-9]{2}$/.test(entry.work_package ?? "")) {
      errors.push(`${prefix}.work_package is invalid`);
    }
    if (workPackages.has(entry.work_package)) {
      errors.push(`${prefix}.work_package is duplicated: ${entry.work_package}`);
    }
    workPackages.add(entry.work_package);
    for (const engine of ["aot", "llvm_jit", "mir"]) {
      if (!engineValues.has(entry.engines?.[engine])) errors.push(`${prefix}.engines.${engine} is invalid`);
    }
    if (!maturityValues.has(entry.maturity)) errors.push(`${prefix}.maturity is invalid`);
    if (!statusValues.has(entry.baseline?.expected_status)) {
      errors.push(`${prefix}.baseline.expected_status is invalid`);
    }
    if (!entry.baseline?.owner || !entry.baseline?.classification_candidates?.length) {
      errors.push(`${prefix}.baseline owner and classification candidates are required`);
    }
    if (entry.baseline?.next_reproduction !== "aot") {
      errors.push(`${prefix}.baseline.next_reproduction must be aot`);
    }
  }

  for (const source of actualSources) {
    if (!sources.has(source)) errors.push(`manifest source coverage missing: ${source}`);
  }
  return { errors, actualSources };
}

function nestedFrontendCodes(outcome) {
  if (typeof outcome?.stdout !== "string" || outcome.stdout.length === 0) return [];
  try {
    const frontend = JSON.parse(outcome.stdout);
    const codes = [];
    for (const diagnostic of frontend.diagnostics ?? []) {
      if (typeof diagnostic.code === "string") codes.push(diagnostic.code);
      for (const code of diagnostic.codes ?? []) {
        if (typeof code === "string") codes.push(code);
      }
    }
    return unique(codes);
  } catch {
    return [];
  }
}

function classify(outcome, processResult) {
  const codes = unique((outcome?.diagnostics ?? []).flatMap((diagnostic) => [
    ...(typeof diagnostic.code === "string" ? [diagnostic.code] : []),
    ...((diagnostic.codes ?? []).filter((code) => typeof code === "string")),
  ]));
  if (outcome?.audit?.some((event) => event.event === "execution.completed")) return "aot_executed";
  if (codes.some((code) => code === "execution.aot.frontend_failed")) return "frontend_failed";
  if (codes.some((code) => code === "execution.aot.backend_failed")) return "backend_failed";
  if (codes.some((code) => code === "execution.aot.link_failed")) return "link_failed";
  if (processResult.signal) return "signaled";
  if (processResult.error?.code === "ETIMEDOUT") return "timed_out";
  return "unclassified_failure";
}

function reproduceCommand(entry, outcomePath) {
  const target = entry.driver ?? entry.source;
  const capabilities = entry.required_capabilities.flatMap((capability) => ["--capability", capability]);
  const dependencies = entry.dependencies.flatMap((dependency) => ["--dependency", dependency]);
  const experimentalEffects = entry.experimental_effects ? ["--experimental-effects"] : [];
  return [
    "tools/reml/target/debug/reml",
    "run",
    "--engine", "aot",
    "--profile", entry.profile,
    "--stage-timeout-ms", "120000",
    "--timeout-ms", "30000",
    "--outcome", outcomePath,
    ...experimentalEffects,
    ...capabilities,
    ...dependencies,
    target,
  ];
}

if (!fs.existsSync(manifestPath)) fail(`manifest is missing: ${manifestPath}`);
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
const validation = validateManifest(manifest);
if (validation.errors.length > 0) fail(validation.errors.join("\n"));

if (checkOnly && !collect) {
  console.log(JSON.stringify({
    valid: true,
    entries: manifest.entries.length,
    source_files: validation.actualSources.length,
    golden_update_policy: manifest.golden_update_policy,
  }));
  process.exit(0);
}

if (!fs.existsSync(executionBin)) fail(`execution binary is missing: ${executionBin}`);
fs.mkdirSync(outputRoot, { recursive: true });
const results = [];

for (const entry of manifest.entries) {
  const sampleRoot = path.join(outputRoot, entry.id, "aot");
  fs.mkdirSync(sampleRoot, { recursive: true });
  const outcomePath = path.join(sampleRoot, "outcome.json");
  const command = reproduceCommand(entry, outcomePath);
  const processResult = spawnSync(path.resolve(repoRoot, command[0]), command.slice(1), {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    timeout: 180_000,
    env: { ...process.env },
  });
  fs.writeFileSync(path.join(sampleRoot, "stdout.log"), processResult.stdout ?? "");
  fs.writeFileSync(path.join(sampleRoot, "stderr.log"), processResult.stderr ?? "");
  let outcome = null;
  if (fs.existsSync(outcomePath)) {
    try {
      outcome = JSON.parse(fs.readFileSync(outcomePath, "utf8"));
    } catch {
      outcome = null;
    }
  }
  const status = classify(outcome, processResult);
  const engineCodes = unique((outcome?.diagnostics ?? []).flatMap((diagnostic) => [
    ...(typeof diagnostic.code === "string" ? [diagnostic.code] : []),
    ...((diagnostic.codes ?? []).filter((code) => typeof code === "string")),
  ]));
  const frontendCodes = nestedFrontendCodes(outcome);
  const actualBlockingDiagnostics = status === "frontend_failed" ? frontendCodes : engineCodes;
  const expectedBlockingDiagnostics = unique(entry.baseline.blocking_diagnostics);
  const diagnosticMatches = JSON.stringify(actualBlockingDiagnostics) === JSON.stringify(expectedBlockingDiagnostics);
  results.push({
    id: entry.id,
    source: entry.source,
    work_package: entry.work_package,
    expected_status: entry.baseline.expected_status,
    actual_status: status,
    status_matches: status === entry.baseline.expected_status,
    diagnostic_matches: diagnosticMatches,
    process_status: processResult.status,
    process_signal: processResult.signal,
    termination: outcome?.termination ?? null,
    program_exit_status: outcome?.exit_status ?? null,
    engine_diagnostic_codes: engineCodes,
    frontend_diagnostic_codes: frontendCodes,
    blocking_diagnostic_codes: actualBlockingDiagnostics,
    classification_candidates: entry.baseline.classification_candidates,
    owner: entry.baseline.owner,
    reproduction_command: command.join(" "),
    artifact_directory: path.relative(repoRoot, sampleRoot),
  });
  console.error(`${entry.id}: ${status}`);
}

const byStatus = Object.fromEntries(unique(results.map((result) => result.actual_status)).map((status) => [
  status,
  results.filter((result) => result.actual_status === status).length,
]));
const statusMismatches = results.filter((result) => !result.status_matches);
const diagnosticMismatches = results.filter((result) => !result.diagnostic_matches);
const summary = {
  schema_version: 1,
  suite: manifest.suite,
  generated_at: new Date().toISOString(),
  host: {
    platform: process.platform,
    arch: process.arch,
    release: os.release(),
  },
  execution_binary: path.relative(repoRoot, executionBin),
  manifest: path.relative(repoRoot, manifestPath),
  samples: results.length,
  by_status: byStatus,
  baseline_status_mismatches: statusMismatches.map((result) => result.id),
  baseline_diagnostic_mismatches: diagnosticMismatches.map((result) => result.id),
  results,
};
fs.writeFileSync(path.join(outputRoot, "summary.json"), `${JSON.stringify(summary, null, 2)}\n`);
console.log(JSON.stringify({
  samples: summary.samples,
  by_status: summary.by_status,
  baseline_status_mismatches: summary.baseline_status_mismatches,
  baseline_diagnostic_mismatches: summary.baseline_diagnostic_mismatches,
  output: path.relative(repoRoot, path.join(outputRoot, "summary.json")),
}));
process.exit(statusMismatches.length === 0 && diagnosticMismatches.length === 0 ? 0 : 1);
