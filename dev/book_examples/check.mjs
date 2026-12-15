#!/usr/bin/env node

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const scriptDir = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDir, "../..");
const args = process.argv.slice(2);

function option(name, fallback) {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : fallback;
}

const checkMode = args.includes("--check");
const syncOnly = args.includes("--sync-only");
if (!checkMode && !syncOnly) {
  console.error("usage: node dev/book_examples/check.mjs --check [--reml-bin PATH] [--manifest PATH]");
  console.error("       node dev/book_examples/check.mjs --sync-only [--manifest PATH]");
  process.exit(2);
}

const bookRoot = resolve(repoRoot, "docs/books/programming/examples");
const manifestPath = resolve(repoRoot, option("--manifest", resolve(bookRoot, "manifest.csv")));
const remlBin = resolve(repoRoot, option("--reml-bin", "tools/reml/target/debug/reml"));
const snapshotRoot = resolve(bookRoot, "V08/fixtures/snapshots");
const allowedKinds = new Set([
  "runnable",
  "check-only",
  "compile-fail",
  "runtime-fail",
  "platform-specific",
  "excerpt",
  "schematic",
  "exercise-solution",
]);
const allowedValidations = new Set([
  "check-test-run",
  "check-run",
  "check",
  "check-release",
  "check-fail",
  "check-experimental",
  "check-experimental-run",
  "check-experimental-fail",
  "check-experimental-beta-fail",
  "run-fail",
  "sync-only",
]);
const allowedFeatureContracts = new Set([
  "none",
  "trait-qualified-dispatch",
  "trait-constrained-return",
  "trait-constrained-closure",
  "trait-constrained-recursion",
  "trait-obligation-rejection",
  "trait-impl-conformance-rejection",
  "effect-handler-resume-nested",
]);
const mirTraitContracts = new Set([
  "trait-qualified-dispatch",
  "trait-constrained-return",
  "trait-constrained-closure",
  "trait-constrained-recursion",
]);
const diagnosticTraitContracts = new Set([
  "trait-obligation-rejection",
  "trait-impl-conformance-rejection",
]);
const experimentalMirContracts = new Set(["effect-handler-resume-nested"]);
const allowedEvidenceScopes = new Set([
  "pure-model",
  "frontend-contract",
  "public-execution",
  "host-tested",
  "integrated",
]);

function parseManifest(path) {
  const lines = readFileSync(path, "utf8").trimEnd().split(/\r?\n/);
  const header = lines.shift().split(",");
  return lines.filter(Boolean).map((line, index) => {
    const fields = line.split(",");
    if (fields.length !== header.length) {
      throw new Error(`${path}:${index + 2}: expected ${header.length} fields but got ${fields.length}`);
    }
    return Object.fromEntries(header.map((name, fieldIndex) => [name, fields[fieldIndex]]));
  });
}

function run(commandArgs, expectedExit, label) {
  if (process.env.BOOK_EXAMPLE_PROGRESS === "1") console.error(`RUN ${label}`);
  const result = spawnSync(remlBin, commandArgs, {
    cwd: repoRoot,
    env: { ...process.env, REML_SNAPSHOT_ROOT: snapshotRoot, REML_UPDATE_SNAPSHOTS: "0" },
    encoding: "utf8",
    timeout: 30_000,
  });
  if (result.error) {
    throw new Error(`${label}: ${result.error.message}`);
  }
  if (result.status !== expectedExit) {
    throw new Error(
      `${label}: expected exit ${expectedExit} but got ${result.status}\nstdout:\n${result.stdout}\nstderr:\n${result.stderr}`,
    );
  }
  return result;
}

function diagnosticCodes(stdout) {
  const payload = JSON.parse(stdout);
  return (payload.diagnostics ?? []).map((diagnostic) => diagnostic.code).filter(Boolean);
}

function validateEntry(entry) {
  if (!allowedKinds.has(entry.kind)) {
    throw new Error(`${entry.example_id}: unknown kind ${entry.kind}`);
  }
  if (!allowedValidations.has(entry.validation)) {
    throw new Error(`${entry.example_id}: unknown validation ${entry.validation}`);
  }
  if (!allowedFeatureContracts.has(entry.feature_contract)) {
    throw new Error(`${entry.example_id}: unknown feature contract ${entry.feature_contract}`);
  }
  if (!allowedEvidenceScopes.has(entry.evidence_scope)) {
    throw new Error(`${entry.example_id}: unknown evidence scope ${entry.evidence_scope}`);
  }
  if (entry.evidence_scope === "integrated" && !entry.companion_evidence) {
    throw new Error(`${entry.example_id}: integrated evidence requires companion_evidence`);
  }
  if (entry.companion_evidence) {
    const companionPath = resolve(repoRoot, entry.companion_evidence);
    if (!companionPath.startsWith(`${repoRoot}${sep}`) || !existsSync(companionPath)) {
      throw new Error(`${entry.example_id}: missing or out-of-root companion evidence ${entry.companion_evidence}`);
    }
  }
  if (entry.feature_contract === "none" && entry.feature_observation !== "not-required") {
    throw new Error(`${entry.example_id}: feature_contract none requires feature_observation not-required`);
  }
  if (mirTraitContracts.has(entry.feature_contract)) {
    const expectedObservation = `mir-exit:${entry.expected_exit}`;
    if (
      entry.validation !== "check-run" ||
      entry.engine !== "mir" ||
      entry.feature_observation !== expectedObservation
    ) {
      throw new Error(
        `${entry.example_id}: ${entry.feature_contract} requires check-run, mir, and ${expectedObservation}`,
      );
    }
  }
  if (diagnosticTraitContracts.has(entry.feature_contract)) {
    const expectedObservation = `diagnostic:${entry.expected_diagnostic}`;
    if (
      entry.validation !== "check-fail" ||
      entry.engine !== "frontend" ||
      entry.feature_observation !== expectedObservation
    ) {
      throw new Error(
        `${entry.example_id}: ${entry.feature_contract} requires check-fail, frontend, and ${expectedObservation}`,
      );
    }
  }
  if (experimentalMirContracts.has(entry.feature_contract)) {
    const expectedObservation = `mir-exit:${entry.expected_exit}`;
    if (
      entry.validation !== "check-experimental-run" ||
      entry.engine !== "mir" ||
      entry.feature_observation !== expectedObservation
    ) {
      throw new Error(
        `${entry.example_id}: ${entry.feature_contract} requires check-experimental-run, mir, and ${expectedObservation}`,
      );
    }
  }
  const sourcePath = resolve(repoRoot, entry.path);
  if (!sourcePath.startsWith(`${bookRoot}${sep}`) || !existsSync(sourcePath)) {
    throw new Error(`${entry.example_id}: missing or out-of-root path ${entry.path}`);
  }
  if (entry.status !== "active" || syncOnly || entry.validation === "sync-only") {
    return;
  }
  if (!existsSync(remlBin)) {
    throw new Error(`public reml binary is missing: ${relative(repoRoot, remlBin)}`);
  }
  const expectedExit = Number(entry.expected_exit);
  if (entry.validation === "check-test-run") {
    run(["check", entry.path, "--output", "json"], 0, `${entry.example_id} check`);
    run(["test", "--compat-main", "--engine", "mir", "--report", "json", entry.path], 0, `${entry.example_id} test`);
    run(["run", "--engine", "mir", "--profile", "normal", entry.path], expectedExit, `${entry.example_id} run`);
  } else if (entry.validation === "check-run") {
    run(["check", entry.path, "--output", "json"], 0, `${entry.example_id} check`);
    const runArgs = ["run", "--engine", entry.engine, "--profile", "normal"];
    if (entry.target !== "native") runArgs.push("--target", entry.target);
    if (entry.target === "wasm32-wasip2") {
      // 書籍の WASI 0.2 例は WIT ライブラリとして実行する。
      runArgs.push("--entry", "reactor", "--host", "wasmtime");
    }
    runArgs.push(entry.path);
    run(runArgs, expectedExit, `${entry.example_id} run`);
  } else if (entry.validation === "check") {
    run(["check", entry.path, "--output", "json"], expectedExit, `${entry.example_id} check`);
  } else if (entry.validation === "check-release") {
    const result = run(
      ["check", entry.path, "--build-profile", "release", "--output", "json"],
      expectedExit,
      `${entry.example_id} check-release`,
    );
    const codes = diagnosticCodes(result.stdout);
    if (entry.expected_diagnostic && !codes.includes(entry.expected_diagnostic)) {
      throw new Error(`${entry.example_id}: expected diagnostic ${entry.expected_diagnostic}; got ${codes.join("|")}`);
    }
  } else if (entry.validation === "check-fail") {
    const result = run(["check", entry.path, "--output", "json"], expectedExit, `${entry.example_id} check-fail`);
    const codes = diagnosticCodes(result.stdout);
    if (!codes.includes(entry.expected_diagnostic)) {
      throw new Error(`${entry.example_id}: expected diagnostic ${entry.expected_diagnostic}; got ${codes.join("|")}`);
    }
  } else if (entry.validation === "check-experimental") {
    run(
      ["check", entry.path, "--experimental-effects", "--output", "json"],
      expectedExit,
      `${entry.example_id} check-experimental`,
    );
  } else if (entry.validation === "check-experimental-run") {
    run(
      ["check", entry.path, "--experimental-effects", "--output", "json"],
      0,
      `${entry.example_id} check-experimental-run`,
    );
    run(
      ["run", "--engine", entry.engine, "--profile", "normal", "--experimental-effects", entry.path],
      expectedExit,
      `${entry.example_id} run-experimental`,
    );
  } else if (entry.validation === "check-experimental-fail") {
    const result = run(
      ["check", entry.path, "--experimental-effects", "--output", "json"],
      expectedExit,
      `${entry.example_id} check-experimental-fail`,
    );
    const codes = diagnosticCodes(result.stdout);
    if (!codes.includes(entry.expected_diagnostic)) {
      throw new Error(`${entry.example_id}: expected diagnostic ${entry.expected_diagnostic}; got ${codes.join("|")}`);
    }
  } else if (entry.validation === "check-experimental-beta-fail") {
    const result = run(
      ["check", entry.path, "--experimental-effects", "--effect-stage", "beta", "--output", "json"],
      expectedExit,
      `${entry.example_id} check-experimental-beta-fail`,
    );
    const codes = diagnosticCodes(result.stdout);
    if (!codes.includes(entry.expected_diagnostic)) {
      throw new Error(`${entry.example_id}: expected diagnostic ${entry.expected_diagnostic}; got ${codes.join("|")}`);
    }
  } else if (entry.validation === "run-fail") {
    const result = run(["run", "--engine", entry.engine, entry.path], expectedExit, `${entry.example_id} run-fail`);
    const combined = `${result.stdout}\n${result.stderr}`;
    if (entry.expected_diagnostic && !combined.includes(entry.expected_diagnostic)) {
      throw new Error(`${entry.example_id}: expected runtime diagnostic ${entry.expected_diagnostic}`);
    }
  }
}

function markdownFiles(path) {
  if (!existsSync(path)) return [];
  if (statSync(path).isFile()) return path.endsWith(".md") ? [path] : [];
  return readdirSync(path).flatMap((name) => markdownFiles(resolve(path, name)));
}

function validateMarkdownSync(entries) {
  const byId = new Map(entries.map((entry) => [entry.example_id, entry]));
  const currentVolumes = resolve(repoRoot, "docs/books/programming/volumes");
  const currentVolumeSources = readdirSync(currentVolumes)
    .filter((name) => /^V\d{2}-.+\.md$/.test(name))
    .sort()
    .map((name) => resolve(currentVolumes, name));
  if (currentVolumeSources.length !== 15) {
    throw new Error(`expected 15 current book volumes, found ${currentVolumeSources.length}`);
  }
  const roots = [
    resolve(bookRoot, "README.md"),
    ...currentVolumeSources,
  ];
  const marker = /<!-- book-example: ([A-Z0-9-]+) -->\s*```reml\n([\s\S]*?)\n```/g;
  let markers = 0;
  for (const path of roots.flatMap(markdownFiles)) {
    const markdown = readFileSync(path, "utf8");
    for (const match of markdown.matchAll(marker)) {
      markers += 1;
      const entry = byId.get(match[1]);
      if (!entry) throw new Error(`${relative(repoRoot, path)}: unknown example marker ${match[1]}`);
      const source = readFileSync(resolve(repoRoot, entry.path), "utf8").trimEnd();
      if (match[2].trimEnd() !== source) {
        throw new Error(`${relative(repoRoot, path)}: code block differs from ${entry.path}`);
      }
    }
  }
  if (markers === 0) throw new Error("no book-example synchronization marker was found");
  return markers;
}

try {
  const entries = parseManifest(manifestPath);
  const ids = new Set();
  const failures = [];
  for (const entry of entries) {
    if (!entry.example_id || ids.has(entry.example_id)) throw new Error(`duplicate or empty example id: ${entry.example_id}`);
    ids.add(entry.example_id);
    try {
      validateEntry(entry);
    } catch (error) {
      failures.push(entry.example_id);
      console.error(entry.example_id, error instanceof Error ? error.message : String(error));
    }
  }
  const markers = validateMarkdownSync(entries);
  if (failures.length) {
    throw new Error('失敗した書籍例 ' + failures.length + '/' + entries.length + ' ' + failures.join(', '));
  }
  const exercisedFeatures = entries.filter((entry) => entry.feature_contract !== "none").length;
  console.log(
    `book examples: ${entries.length} entries passed; ${markers} synchronized code block(s); ${exercisedFeatures} feature oracle(s)`,
  );
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
