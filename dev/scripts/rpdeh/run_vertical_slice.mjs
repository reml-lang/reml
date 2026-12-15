#!/usr/bin/env node

import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repository = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const fixture = join(repository, "tests/examples/spec-gap-closure/program-design/positive");
const output = resolve(argument("--output") ?? join(repository, "reports/build-artifacts/program-design-evidence/rpdeh-current"));
const reml = resolve(process.env.REML_BIN ?? join(repository, "tools/reml/target/debug/reml"));
mkdirSync(output, { recursive: true });

const policy = join(fixture, "architecture-policy.json");
const application = join(fixture, "application.reml");
const dependencies = ["domain.reml", "adapter.reml", "platform.reml"].map((name) => join(fixture, name));
const projectSha256 = digestProject(fixture);

const architecturePath = join(output, "architecture-report.json");
runToFile([
  "architecture", "check", "--policy", policy, "--output", "json",
  "--now-epoch-seconds", "100", fixture,
], architecturePath);

const mirPath = join(output, "measurement-mir.json");
run([
  "measure", "--scenario", "program-design-mir", "--warmup", "0", "--samples", "2",
  "--expect-exit", "0", "--report", mirPath, "--", "--engine", "mir", application,
]);

const aotPath = join(output, "measurement-aot.json");
const aotRun = ["--engine", "aot"];
for (const dependency of dependencies) aotRun.push("--dependency", dependency);
aotRun.push(application);
run([
  "measure", "--scenario", "program-design-aot", "--warmup", "0", "--samples", "2",
  "--expect-exit", "0", "--report", aotPath, "--", ...aotRun,
]);

const request = {
  schema: "reml.promotion-request/2",
  artifact_sha256: projectSha256,
  profile_artifact_sha256: projectSha256,
  required_gates: ["aot", "architecture", "mir"],
  evidence: [
    evidence("architecture", architecturePath, projectSha256),
    evidence("mir", mirPath, projectSha256),
    evidence("aot", aotPath, projectSha256),
  ],
  waivers: [],
};
const requestPath = join(output, "promotion-request.json");
writeJson(requestPath, request);
const decisionPath = join(output, "promotion-decision.json");
runToFile(["release", "verify", requestPath, "--now-epoch-seconds", "100", "--output", "json"], decisionPath);

const bundle = {
  schema: "reml.program-design-evidence-bundle/1",
  fixture: relative(repository, fixture),
  artifact_sha256: projectSha256,
  evidence: {
    architecture: relative(repository, architecturePath),
    measurement_mir: relative(repository, mirPath),
    measurement_aot: relative(repository, aotPath),
    promotion_request: relative(repository, requestPath),
    promotion_decision: relative(repository, decisionPath),
  },
  limitations: [
    "The fixture uses deterministic in-memory decisions and is not a production service.",
    "Dependency graph evidence and executable evidence share a project digest; this does not claim a general Reml module linker.",
    "Measurements describe this host, binary, fixture, and sample set only.",
  ],
};
writeJson(join(output, "evidence-bundle.json"), bundle);
console.log(join(output, "evidence-bundle.json"));

function argument(name) {
  const index = process.argv.indexOf(name);
  if (index < 0) return undefined;
  if (!process.argv[index + 1]) fail(`${name} requires a value`);
  return process.argv[index + 1];
}

function run(args) {
  const result = spawnSync(reml, args, { cwd: repository, encoding: "utf8" });
  if (result.status !== 0) fail(`${basename(reml)} ${args.join(" ")} failed (${result.status})\n${result.stdout}${result.stderr}`);
  return result.stdout;
}

function runToFile(args, path) {
  const stdout = run(args);
  writeFileSync(path, stdout);
}

function evidence(gate, path, artifactSha256) {
  return {
    gate,
    status: "pass",
    artifact_sha256: artifactSha256,
    evidence_sha256: digest(readFileSync(path)),
    reason: null,
  };
}

function digestProject(root) {
  const hash = createHash("sha256");
  for (const name of readdirSync(root).sort()) {
    const path = join(root, name);
    hash.update(name);
    hash.update("\0");
    hash.update(readFileSync(path));
    hash.update("\0");
  }
  return hash.digest("hex");
}

function digest(bytes) {
  return createHash("sha256").update(bytes).digest("hex");
}

function writeJson(path, value) {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

function fail(message) {
  console.error(message);
  process.exit(1);
}
