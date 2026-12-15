#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

export const RESULT_STATES = Object.freeze([
  "passed",
  "executed_unverified",
  "frontend_failed",
  "mir_validation_failed",
  "backend_failed",
  "link_failed",
  "runtime_failed",
  "timed_out",
  "signaled",
  "unsupported",
  "golden_mismatch",
  "semantic_divergence",
  "environment_blocked",
  "not_run_aot_gate",
  "not_run_deferred",
  "not_run_unsupported",
  "unclassified_failure",
]);

const defaultRepoRoot = path.resolve(import.meta.dirname, "../..");

function unique(values) {
  return [...new Set(values)].sort();
}

export function outcomeDiagnosticCodes(outcome) {
  return unique((outcome?.diagnostics ?? []).flatMap((diagnostic) => [
    ...(typeof diagnostic.code === "string" ? [diagnostic.code] : []),
    ...((diagnostic.codes ?? []).filter((code) => typeof code === "string")),
  ]));
}

export function classifyExecution(outcome, processResult = {}) {
  const stderrCodes = typeof processResult.stderr === "string"
    ? [...processResult.stderr.matchAll(/\b([a-z][a-z0-9_]*(?:\.[a-z0-9_]+){2,})\s*:/g)].map((match) => match[1])
    : [];
  const codes = unique([...outcomeDiagnosticCodes(outcome), ...stderrCodes]);
  if (processResult.error?.code === "ETIMEDOUT") return "timed_out";
  if (processResult.error?.code === "ENOENT") return "environment_blocked";
  if (processResult.signal) return "signaled";
  if (codes.some((code) => new Set([
    "execution.aot.toolchain_unavailable",
    "execution.jit.compiler_unavailable",
    "execution.jit.executor_unavailable",
    "execution.jit.lli_unavailable",
    "execution.jit.orc_unavailable",
    "execution.mir.frontend_unavailable",
  ]).has(code))) {
    return "environment_blocked";
  }
  if (codes.some((code) => code.includes("unsupported") || code.endsWith(".unavailable"))) {
    return "unsupported";
  }
  if (codes.includes("execution.aot.frontend_failed") || codes.includes("execution.mir.frontend_failed")) {
    return "frontend_failed";
  }
  if (codes.some((code) => code.startsWith("execution.mir.validation"))) return "mir_validation_failed";
  if (codes.includes("execution.aot.backend_failed") || codes.includes("execution.jit.backend_failed")) {
    return "backend_failed";
  }
  if (codes.includes("execution.aot.link_failed")) return "link_failed";
  if (outcome?.termination && outcome.termination !== "exited") return "runtime_failed";
  if (outcome?.termination === "exited" && outcome?.exit_status !== 0) return "runtime_failed";
  if (outcome?.audit?.some((event) => event.event === "execution.completed")) {
    return "executed_unverified";
  }
  return "unclassified_failure";
}

export function compareGolden(repoRoot, entry, outcome) {
  const expectedRoot = path.join(repoRoot, entry.expected);
  const compared = [];
  const mismatches = [];
  const stdoutPath = path.join(expectedRoot, "stdout.txt");
  if (fs.existsSync(stdoutPath)) {
    compared.push("stdout");
    const expected = fs.readFileSync(stdoutPath, "utf8");
    if ((outcome?.stdout ?? "") !== expected) mismatches.push("stdout");
  }
  const stderrPath = path.join(expectedRoot, "stderr.txt");
  if (fs.existsSync(stderrPath)) {
    compared.push("stderr");
    const expected = fs.readFileSync(stderrPath, "utf8");
    if ((outcome?.stderr ?? "") !== expected) mismatches.push("stderr");
  }
  const exitPath = path.join(expectedRoot, "exit.json");
  if (fs.existsSync(exitPath)) {
    compared.push("exit");
    const expected = JSON.parse(fs.readFileSync(exitPath, "utf8"));
    if (outcome?.termination !== expected.termination) mismatches.push("termination");
    if (outcome?.exit_status !== expected.status) mismatches.push("exit_status");
  }
  const diagnosticsPath = path.join(expectedRoot, "diagnostics.json");
  if (fs.existsSync(diagnosticsPath)) {
    compared.push("diagnostics");
    const expected = JSON.parse(fs.readFileSync(diagnosticsPath, "utf8"));
    if (JSON.stringify(outcomeDiagnosticCodes(outcome)) !== JSON.stringify(unique(expected.codes ?? []))) {
      mismatches.push("diagnostics");
    }
  }
  return { compared, mismatches, hasGolden: compared.length > 0, matches: mismatches.length === 0 };
}

export function differentialProjection(outcome) {
  return {
    termination: outcome?.termination ?? null,
    exit_status: outcome?.exit_status ?? null,
    signal: outcome?.signal ?? null,
    stdout: outcome?.stdout ?? "",
    stderr: outcome?.stderr ?? "",
    diagnostics: outcomeDiagnosticCodes(outcome),
  };
}

export function testEventProjection(events = []) {
  return events.map((event) => ({
    case: event.case,
    status: event.status,
    diagnostic_code: event.diagnostic_code ?? null,
    actual: event.status === "failed" ? event.actual ?? null : null,
    expected: event.status === "failed" ? event.expected ?? null : null,
    span: event.status === "failed" ? event.span ?? null : null,
  }));
}

export function enginePolicyState(entry, engine) {
  const policy = entry.engines?.[engine] ?? "unsupported";
  if (policy === "required") return null;
  if (policy === "deferred") return "not_run_deferred";
  return "not_run_unsupported";
}

export function parseFeatureRequirement(value) {
  const match = /^(.+)@([1-9][0-9]*)$/.exec(value);
  if (!match) throw new Error(`invalid feature requirement: ${value}`);
  return { id: match[1], minVersion: Number(match[2]) };
}

export function auditFeaturePolicies(manifest, descriptorDocument) {
  const descriptors = new Map((descriptorDocument?.engines ?? []).map((item) => [item.engine, item]));
  const errors = [];
  for (const entry of manifest.entries) {
    for (const engine of ["aot", "llvm_jit", "mir"]) {
      const policy = entry.engines[engine];
      const requirements = (entry.required_features?.[engine] ?? []).map(parseFeatureRequirement);
      const descriptor = descriptors.get(engine);
      if (!descriptor) {
        errors.push(`${entry.id}/${engine}: engine descriptor is missing`);
        continue;
      }
      const capabilities = new Map(descriptor.feature_capabilities.map((item) => [item.id, item]));
      let hasBlockingFeature = false;
      for (const requirement of requirements) {
        const capability = capabilities.get(requirement.id);
        if (!capability) {
          errors.push(`${entry.id}/${engine}: unknown feature ${requirement.id}`);
          continue;
        }
        if (capability.version < requirement.minVersion) {
          errors.push(`${entry.id}/${engine}: ${requirement.id} requires ${requirement.minVersion}, available ${capability.version}`);
        }
        if (capability.support !== "supported") hasBlockingFeature = true;
        if (policy === "required" && capability.support !== "supported") {
          errors.push(`${entry.id}/${engine}: required lane declares ${requirement.id}=${capability.support}`);
        }
      }
      if (policy === "deferred" && !hasBlockingFeature) {
        errors.push(`${entry.id}/${engine}: deferred lane has no deferred/unsupported feature requirement`);
      }
    }
  }
  return errors;
}

function parseArguments(argv) {
  const options = {
    engine: "aot",
    differential: false,
    sample: null,
    wave: null,
    allowFailures: false,
    updateGolden: false,
    outputDir: "reports/build-artifacts/language-impl-samples/current",
    executionBin: "tools/reml/target/debug/reml",
  };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === "--engine") options.engine = argv[++index];
    else if (arg === "--differential") options.differential = true;
    else if (arg === "--sample") options.sample = argv[++index];
    else if (arg === "--wave") options.wave = argv[++index];
    else if (arg === "--allow-failures") options.allowFailures = true;
    else if (arg === "--update-golden") options.updateGolden = true;
    else if (arg === "--output-dir") options.outputDir = argv[++index];
    else if (arg === "--execution-bin") options.executionBin = argv[++index];
    else throw new Error(`unknown option: ${arg}`);
  }
  if (!new Set(["aot", "llvm_jit", "mir"]).has(options.engine)) {
    throw new Error(`unknown engine: ${options.engine}`);
  }
  if (options.differential && options.engine !== "aot") {
    throw new Error("--differential cannot be combined with --engine");
  }
  if (options.updateGolden && options.differential) {
    throw new Error("--update-golden cannot be combined with --differential");
  }
  if (options.updateGolden && !options.sample) {
    throw new Error("--update-golden requires --sample for reviewable scope");
  }
  if (options.updateGolden && process.env.CI) {
    throw new Error("--update-golden is forbidden when CI is set");
  }
  return options;
}

export function commandFor(repoRoot, executionBin, entry, engine, outcomePath, testEventsPath = null) {
  const command = [
    path.resolve(repoRoot, executionBin),
    "run", "--engine", engine,
    "--profile", entry.profile,
    "--stage-timeout-ms", "120000",
    "--timeout-ms", "30000",
    "--outcome", outcomePath,
  ];
  if (testEventsPath) {
    command.push("--env", `REML_TEST_EVENTS_PATH=${testEventsPath}`);
    command.push("--env", `REML_EXECUTION_ENGINE=${engine}`);
  }
  if (entry.experimental_effects) command.push("--experimental-effects");
  if (engine === "llvm_jit") command.push("--capability", "jit");
  for (const capability of entry.required_capabilities) command.push("--capability", capability);
  for (const feature of entry.required_features?.[engine] ?? []) command.push("--require-feature", feature);
  for (const dependency of entry.dependencies) command.push("--dependency", dependency);
  command.push(entry.driver ?? entry.source);
  return command;
}

function runEngine(repoRoot, executionBin, outputRoot, entry, engine) {
  const engineRoot = path.join(outputRoot, entry.id, engine);
  fs.mkdirSync(engineRoot, { recursive: true });
  const outcomePath = path.join(engineRoot, "outcome.json");
  const testEventsPath = path.join(engineRoot, "test-events.jsonl");
  if (fs.existsSync(testEventsPath)) fs.unlinkSync(testEventsPath);
  const command = commandFor(repoRoot, executionBin, entry, engine, outcomePath, testEventsPath);
  const startedAt = process.hrtime.bigint();
  const processResult = spawnSync(command[0], command.slice(1), {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    timeout: 180_000,
    env: {
      ...process.env,
      REML_TEST_EVENTS_PATH: testEventsPath,
      REML_EXECUTION_ENGINE: engine,
    },
  });
  const durationMs = Number(process.hrtime.bigint() - startedAt) / 1_000_000;
  fs.writeFileSync(path.join(engineRoot, "stdout.log"), processResult.stdout ?? "");
  fs.writeFileSync(path.join(engineRoot, "stderr.log"), processResult.stderr ?? "");
  let outcome = null;
  if (fs.existsSync(outcomePath)) {
    try {
      outcome = JSON.parse(fs.readFileSync(outcomePath, "utf8"));
    } catch {
      outcome = null;
    }
  }
  const testEvents = fs.existsSync(testEventsPath)
    ? fs.readFileSync(testEventsPath, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line))
    : [];
  let state = classifyExecution(outcome, processResult);
  const golden = state === "executed_unverified"
    ? compareGolden(repoRoot, entry, outcome)
    : { compared: [], mismatches: [], hasGolden: false, matches: false };
  if (state === "executed_unverified" && golden.hasGolden) {
    state = golden.matches ? "passed" : "golden_mismatch";
  }
  return {
    engine,
    state,
    process_status: processResult.status,
    process_signal: processResult.signal,
    duration_ms: Math.round(durationMs * 1000) / 1000,
    output_bytes: Buffer.byteLength(processResult.stdout ?? "") + Buffer.byteLength(processResult.stderr ?? ""),
    diagnostic_codes: outcomeDiagnosticCodes(outcome),
    test_events: testEvents,
    test_event_projection: testEventProjection(testEvents),
    golden,
    projection: differentialProjection(outcome),
    command: command.map((part) => path.isAbsolute(part) ? path.relative(repoRoot, part) : part).join(" "),
    artifact_directory: path.relative(repoRoot, engineRoot),
  };
}

function selectEntries(manifest, options) {
  let entries = manifest.entries;
  if (options.sample) entries = entries.filter((entry) => entry.id === options.sample);
  if (options.wave) entries = entries.filter((entry) => entry.work_package.startsWith(`${options.wave}-`));
  if (entries.length === 0) throw new Error("selected sample set is empty");
  return entries;
}

function writeGoldenCandidate(outputRoot, entry, result) {
  if (!result.projection) return null;
  const candidateRoot = path.join(outputRoot, "golden-candidates", entry.id);
  fs.mkdirSync(candidateRoot, { recursive: true });
  fs.writeFileSync(path.join(candidateRoot, "stdout.txt"), result.projection.stdout);
  fs.writeFileSync(path.join(candidateRoot, "stderr.txt"), result.projection.stderr);
  fs.writeFileSync(path.join(candidateRoot, "exit.json"), `${JSON.stringify({
    termination: result.projection.termination,
    status: result.projection.exit_status,
  }, null, 2)}\n`);
  fs.writeFileSync(path.join(candidateRoot, "diagnostics.json"), `${JSON.stringify({
    codes: result.projection.diagnostics,
  }, null, 2)}\n`);
  return candidateRoot;
}

function renderDashboard(summary) {
  const lines = [
    "# language_impl_samples 実行結果",
    "",
    `- generated_at: ${summary.generated_at}`,
    `- engine: ${summary.selection.engine}`,
    `- differential: ${summary.selection.differential}`,
    "",
    "| sample | work package | engine | state |",
    "|---|---|---|---|",
  ];
  for (const result of summary.results) {
    for (const engine of result.engines) {
      lines.push(`| \`${result.id}\` | ${result.work_package} | \`${engine.engine}\` | \`${engine.state}\` |`);
    }
  }
  lines.push("", "## counts", "");
  for (const [state, count] of Object.entries(summary.counts)) lines.push(`- \`${state}\`: ${count}`);
  lines.push("");
  return lines.join("\n");
}

export function runSuite(options, repoRoot = defaultRepoRoot) {
  const validator = spawnSync(process.execPath, [
    path.join(repoRoot, "dev/scripts/language_impl_samples/baseline.mjs"),
    "--check-manifest",
  ], { cwd: repoRoot, encoding: "utf8" });
  if (validator.status !== 0) {
    throw new Error(`language_impl_samples manifest validation failed: ${validator.stderr || validator.stdout}`);
  }
  const manifestPath = path.join(repoRoot, "tests/integration/language/inputs/manifest.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const outputRoot = path.resolve(repoRoot, options.outputDir);
  fs.mkdirSync(outputRoot, { recursive: true });
  const inspect = spawnSync(path.resolve(repoRoot, options.executionBin), ["engine", "inspect", "--output", "json"], {
    cwd: repoRoot,
    encoding: "utf8",
  });
  if (inspect.status !== 0) {
    throw new Error(`engine feature inspection failed: ${inspect.stderr || inspect.stdout}`);
  }
  const descriptorDocument = JSON.parse(inspect.stdout);
  const featurePolicyErrors = auditFeaturePolicies(manifest, descriptorDocument);
  fs.writeFileSync(path.join(outputRoot, "feature-preflight.json"), `${JSON.stringify({
    schema_version: 1,
    passed: featurePolicyErrors.length === 0,
    errors: featurePolicyErrors,
    descriptors: descriptorDocument,
  }, null, 2)}\n`);
  if (featurePolicyErrors.length > 0) {
    throw new Error(`feature policy preflight failed:\n${featurePolicyErrors.join("\n")}`);
  }
  const entries = selectEntries(manifest, options);
  const results = [];
  for (const entry of entries) {
    const engines = options.differential ? ["aot", "llvm_jit", "mir"] : [options.engine];
    const engineResults = [];
    let aotResult = null;
    if (engines[0] !== "aot") {
      aotResult = runEngine(repoRoot, options.executionBin, outputRoot, entry, "aot");
      engineResults.push(aotResult);
    }
    for (const engine of engines) {
      const policyState = enginePolicyState(entry, engine);
      if (policyState) {
        engineResults.push({ engine, state: policyState });
        continue;
      }
      if (engine !== "aot" && aotResult && aotResult.state !== "passed") {
        engineResults.push({ engine, state: "not_run_aot_gate" });
        continue;
      }
      const result = runEngine(repoRoot, options.executionBin, outputRoot, entry, engine);
      engineResults.push(result);
      if (engine === "aot") aotResult = result;
      if (engine === "aot" && result.state !== "passed" && engines.length > 1) {
        for (const deferredEngine of engines.slice(1)) {
          engineResults.push({ engine: deferredEngine, state: "not_run_aot_gate" });
        }
        break;
      }
    }
    if (options.differential && aotResult?.state === "passed") {
      for (const result of engineResults.filter((item) => item.engine !== "aot" && item.state === "passed")) {
        if (JSON.stringify(result.projection) !== JSON.stringify(aotResult.projection)
            || JSON.stringify(result.test_event_projection) !== JSON.stringify(aotResult.test_event_projection)) {
          result.state = "semantic_divergence";
        }
      }
    }
    results.push({ id: entry.id, work_package: entry.work_package, engines: engineResults });
    if (options.updateGolden) {
      const aot = engineResults.find((result) => result.engine === "aot");
      if (aot && new Set(["passed", "golden_mismatch", "executed_unverified"]).has(aot.state)) {
        writeGoldenCandidate(outputRoot, entry, aot);
      }
    }
    console.error(`${entry.id}: ${engineResults.map((result) => `${result.engine}=${result.state}`).join(", ")}`);
  }
  const terminalResults = results.flatMap((result) => result.engines);
  const failures = terminalResults.filter((result) => !new Set([
    "passed",
    "not_run_aot_gate",
    "not_run_deferred",
    "not_run_unsupported",
  ]).has(result.state));
  const summary = {
    schema_version: 1,
    suite: manifest.suite,
    generated_at: new Date().toISOString(),
    selection: { sample: options.sample, wave: options.wave, engine: options.engine, differential: options.differential },
    results,
    counts: Object.fromEntries(unique(terminalResults.map((result) => result.state)).map((state) => [
      state,
      terminalResults.filter((result) => result.state === state).length,
    ])),
  };
  fs.writeFileSync(path.join(outputRoot, "result.json"), `${JSON.stringify(summary, null, 2)}\n`);
  fs.writeFileSync(path.join(outputRoot, "dashboard.md"), renderDashboard(summary));
  return { summary, exitCode: failures.length === 0 || options.allowFailures ? 0 : 1 };
}

function main() {
  try {
    const options = parseArguments(process.argv.slice(2));
    const result = runSuite(options);
    console.log(JSON.stringify({ counts: result.summary.counts, output: options.outputDir }));
    process.exit(result.exitCode);
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(2);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) main();
