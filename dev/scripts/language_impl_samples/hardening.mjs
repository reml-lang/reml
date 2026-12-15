#!/usr/bin/env node

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";

import { runSuite } from "../../examples/run_language_impl_samples.mjs";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const outputIndex = args.indexOf("--output-dir");
const outputRoot = path.resolve(repoRoot, outputIndex >= 0 ? args[outputIndex + 1] : "reports/build-artifacts/language-impl-samples/phase8-hardening");
const config = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/integration/language/inputs/hardening.json"), "utf8"));
const manifest = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/integration/language/inputs/manifest.json"), "utf8"));

function fail(message) {
  console.error(message);
  process.exit(1);
}

function median(values) {
  if (values.length === 0) return null;
  const sorted = [...values].sort((left, right) => left - right);
  return sorted[Math.floor(sorted.length / 2)];
}

function validate() {
  const errors = [];
  if (config.schema_version !== 1) errors.push("hardening schema_version must be 1");
  if (!Number.isInteger(config.repeat_count) || config.repeat_count < 2) errors.push("repeat_count must be >= 2");
  const categories = config.representatives.map((item) => item.category);
  for (const category of ["evaluator", "parser", "effect", "integration_concurrency"]) {
    if (categories.filter((value) => value === category).length !== 1) errors.push(`category must have exactly one representative: ${category}`);
  }
  const covered = new Set(config.representatives.flatMap((item) => item.dimensions));
  for (const dimension of config.required_dimensions) {
    if (!covered.has(dimension)) errors.push(`hardening dimension is not covered: ${dimension}`);
  }
  const manifestIds = new Set(manifest.entries.map((entry) => entry.id));
  for (const representative of config.representatives) {
    if (!manifestIds.has(representative.sample)) errors.push(`unknown representative: ${representative.sample}`);
    if (!representative.evidence) errors.push(`evidence is missing: ${representative.sample}`);
  }
  if (errors.length > 0) fail(errors.join("\n"));
}

validate();
fs.mkdirSync(outputRoot, { recursive: true });
const representativeResults = [];

for (const representative of config.representatives) {
  const runs = [];
  for (let repeat = 1; repeat <= config.repeat_count; repeat += 1) {
    const runRoot = path.join(outputRoot, representative.category, `run-${repeat}`);
    const { summary } = runSuite({
      engine: "aot",
      differential: true,
      sample: representative.sample,
      wave: null,
      allowFailures: true,
      updateGolden: false,
      outputDir: path.relative(repoRoot, runRoot),
      executionBin: "tools/reml/target/debug/reml",
    }, repoRoot);
    runs.push(summary.results[0]);
  }

  const manifestEntry = manifest.entries.find((entry) => entry.id === representative.sample);
  const requiredEngines = Object.entries(manifestEntry.engines).filter(([, policy]) => policy === "required").map(([engine]) => engine);
  const failures = [];
  for (const [index, run] of runs.entries()) {
    for (const engine of requiredEngines) {
      const result = run.engines.find((item) => item.engine === engine);
      if (result?.state !== "passed") failures.push(`run-${index + 1}:${engine}:${result?.state ?? "missing"}`);
      if ((result?.duration_ms ?? Infinity) > config.max_engine_duration_ms) failures.push(`run-${index + 1}:${engine}:duration_limit`);
    }
  }
  for (const engine of requiredEngines) {
    const projections = runs.map((run) => run.engines.find((item) => item.engine === engine)?.projection);
    if (new Set(projections.map((projection) => JSON.stringify(projection))).size !== 1) failures.push(`${engine}:nondeterministic_projection`);
  }
  const durationByEngine = Object.fromEntries(requiredEngines.map((engine) => [
    engine,
    runs.map((run) => run.engines.find((item) => item.engine === engine)?.duration_ms).filter(Number.isFinite),
  ]));
  representativeResults.push({
    ...representative,
    required_engines: requiredEngines,
    repeats: config.repeat_count,
    status: failures.length === 0 ? "passed" : "failed",
    failures,
    duration_ms: Object.fromEntries(Object.entries(durationByEngine).map(([engine, values]) => [engine, {
      samples: values,
      median: median(values),
      max: values.length > 0 ? Math.max(...values) : null,
    }])),
  });
  console.error(`${representative.category}/${representative.sample}: ${failures.length === 0 ? "passed" : failures.join(",")}`);
}

const performanceBaseline = {
  startup_wall_ms: Object.fromEntries(representativeResults.map((item) => [item.sample, item.duration_ms.aot?.median ?? null])),
  peak_rss_bytes: { value: null, status: "collector_unavailable", owner: "WS-A/WS-E" },
  allocation_count: { value: null, status: "runtime_counter_unavailable", owner: "WS-D/WS-F" },
  jit_warmup_ms: Object.fromEntries(representativeResults.map((item) => [item.sample, item.duration_ms.llvm_jit?.median ?? null])),
  mir_steps: { value: null, status: "outcome_counter_unavailable", owner: "WS-E" },
  comparison_policy: "同一host classのmedianを基準とし、単一実行の絶対時間では失敗させない"
};
const result = {
  schema_version: 1,
  generated_at: new Date().toISOString(),
  host: { platform: process.platform, arch: process.arch, release: os.release() },
  repeat_count: config.repeat_count,
  max_engine_duration_ms: config.max_engine_duration_ms,
  dimensions: config.required_dimensions,
  representatives: representativeResults,
  performance_baseline: performanceBaseline,
  p0_p1_failures: representativeResults.flatMap((item) => item.failures).length,
};
fs.writeFileSync(path.join(outputRoot, "result.json"), `${JSON.stringify(result, null, 2)}\n`);
fs.writeFileSync(path.join(outputRoot, "performance-baseline.json"), `${JSON.stringify(performanceBaseline, null, 2)}\n`);
console.log(JSON.stringify({
  representatives: representativeResults.length,
  passed: representativeResults.filter((item) => item.status === "passed").length,
  p0_p1_failures: result.p0_p1_failures,
  output: path.relative(repoRoot, path.join(outputRoot, "result.json")),
}));
process.exit(result.p0_p1_failures === 0 ? 0 : 1);
