#!/usr/bin/env node

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const SCHEMA = "reml.rrcr-evidence/1";
const KINDS = new Set(["fixture", "contract", "compiler", "provider", "dependency"]);

function sha256(bytes) {
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

function git(repoRoot, args) {
  const result = spawnSync("git", ["-C", repoRoot, ...args], { encoding: "utf8" });
  if (result.status !== 0) throw new Error(result.stderr || `git ${args.join(" ")} failed`);
  return result.stdout;
}

function filesUnder(target) {
  const stat = fs.lstatSync(target);
  if (!stat.isDirectory()) return [target];
  return fs.readdirSync(target, { withFileTypes: true })
    .sort((left, right) => left.name.localeCompare(right.name))
    .flatMap((entry) => filesUnder(path.join(target, entry.name)));
}

export function digestPath(repoRoot, inputPath) {
  const absolute = path.resolve(repoRoot, inputPath);
  if (!fs.existsSync(absolute)) return { path: inputPath, state: "missing", sha256: null };
  const hash = crypto.createHash("sha256");
  for (const file of filesUnder(absolute)) {
    const relative = path.relative(absolute, file) || path.basename(file);
    const stat = fs.lstatSync(file);
    hash.update(`${relative}\0${stat.mode}\0`);
    if (stat.isSymbolicLink()) hash.update(fs.readlinkSync(file));
    else if (stat.isFile()) hash.update(fs.readFileSync(file));
  }
  return { path: inputPath, state: "present", sha256: hash.digest("hex") };
}

export function captureEvidence({ repoRoot, profile, target, inputs }) {
  const status = git(repoRoot, [
    "status", "--porcelain=v1", "--untracked-files=all", "--", ".",
    ":(exclude)reports/build-artifacts/**",
  ]);
  const dirtyDiff = git(repoRoot, ["diff", "--binary", "HEAD", "--", ".", ":(exclude)reports/build-artifacts/**"]);
  return {
    schema: SCHEMA,
    status: "passed",
    captured_at: new Date().toISOString(),
    source: {
      commit: git(repoRoot, ["rev-parse", "HEAD"]).trim(),
      tree: git(repoRoot, ["rev-parse", "HEAD^{tree}"]).trim(),
      dirty_status_sha256: sha256(status),
      dirty_diff_sha256: sha256(dirtyDiff),
    },
    target: { value: target, sha256: sha256(target) },
    profile: { value: profile, sha256: sha256(profile) },
    inputs: Object.fromEntries([...KINDS].map((kind) => [
      kind,
      (inputs[kind] ?? []).map((inputPath) => digestPath(repoRoot, inputPath)),
    ])),
  };
}

export function checkEvidence(document, { repoRoot, profile = null, target = null }) {
  const stale = [];
  if (document.schema !== SCHEMA) stale.push({ field: "schema", expected: SCHEMA, actual: document.schema ?? null });
  const source = captureEvidence({
    repoRoot,
    profile: profile ?? document.profile?.value,
    target: target ?? document.target?.value,
    inputs: Object.fromEntries([...KINDS].map((kind) => [
      kind,
      (document.inputs?.[kind] ?? []).map((entry) => entry.path),
    ])),
  });
  for (const field of ["profile", "target"]) {
    if (JSON.stringify(document[field] ?? null) !== JSON.stringify(source[field])) {
      stale.push({ field, expected: document[field] ?? null, actual: source[field] });
    }
  }
  for (const field of ["commit", "tree", "dirty_status_sha256", "dirty_diff_sha256"]) {
    if (document.source?.[field] !== source.source[field]) {
      stale.push({ field: `source.${field}`, expected: document.source?.[field] ?? null, actual: source.source[field] });
    }
  }
  for (const kind of KINDS) {
    const expected = document.inputs?.[kind] ?? [];
    const actual = source.inputs[kind];
    for (let index = 0; index < Math.max(expected.length, actual.length); index += 1) {
      if (JSON.stringify(expected[index] ?? null) !== JSON.stringify(actual[index] ?? null)) {
        stale.push({ field: `inputs.${kind}[${index}]`, expected: expected[index] ?? null, actual: actual[index] ?? null });
      }
    }
  }
  return { schema: SCHEMA, status: stale.length === 0 ? "passed" : "stale", stale };
}

function parse(argv) {
  const [action, ...rest] = argv;
  const options = { action, output: null, evidence: null, repoRoot: process.cwd(), profile: null, target: null, inputs: {} };
  for (let index = 0; index < rest.length; index += 1) {
    const arg = rest[index];
    if (arg === "--output") options.output = rest[++index];
    else if (arg === "--evidence") options.evidence = rest[++index];
    else if (arg === "--repo-root") options.repoRoot = path.resolve(rest[++index]);
    else if (arg === "--profile") options.profile = rest[++index];
    else if (arg === "--target") options.target = rest[++index];
    else if (arg.startsWith("--") && KINDS.has(arg.slice(2))) {
      const kind = arg.slice(2);
      (options.inputs[kind] ??= []).push(rest[++index]);
    } else throw new Error(`unsupported argument: ${arg}`);
  }
  return options;
}

function main() {
  const options = parse(process.argv.slice(2));
  if (options.action === "capture") {
    if (!options.output || !options.profile || !options.target) {
      throw new Error("capture requires --output, --profile, and --target");
    }
    const document = captureEvidence(options);
    fs.mkdirSync(path.dirname(path.resolve(options.output)), { recursive: true });
    fs.writeFileSync(options.output, `${JSON.stringify(document, null, 2)}\n`);
    console.log(options.output);
    return;
  }
  if (options.action === "check") {
    if (!options.evidence) throw new Error("check requires --evidence");
    const result = checkEvidence(JSON.parse(fs.readFileSync(options.evidence, "utf8")), options);
    console.log(JSON.stringify(result));
    if (result.status !== "passed") process.exitCode = 3;
    return;
  }
  throw new Error("expected capture or check action");
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (error) {
    console.error(error instanceof Error ? error.message : String(error));
    process.exit(2);
  }
}
