#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const args = process.argv.slice(2);
const resultIndex = args.indexOf("--result");
const hardeningIndex = args.indexOf("--hardening-result");
const outputIndex = args.indexOf("--output");
const resultPath = path.resolve(repoRoot, resultIndex >= 0 ? args[resultIndex + 1] : "reports/build-artifacts/language-impl-samples/phase9-differential/result.json");
const hardeningPath = path.resolve(repoRoot, hardeningIndex >= 0 ? args[hardeningIndex + 1] : "reports/build-artifacts/language-impl-samples/phase8-g8/result.json");
const outputPath = path.resolve(repoRoot, outputIndex >= 0 ? args[outputIndex + 1] : "reports/build-artifacts/language-impl-samples/phase9-promotion-audit.json");

const manifest = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/integration/language/inputs/manifest.json"), "utf8"));
const execution = JSON.parse(fs.readFileSync(resultPath, "utf8"));
const hardening = JSON.parse(fs.readFileSync(hardeningPath, "utf8"));
const catalog = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/catalog.json"), "utf8"));
const suites = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/suites.json"), "utf8"));
const errors = [];
const resultById = new Map(execution.results.map((result) => [result.id, result]));

for (const entry of manifest.entries) {
  if (Number(entry.maturity.slice(1)) < 4) errors.push(`${entry.id}: maturity below L4`);
  for (const golden of ["stdout.txt", "exit.json"]) {
    if (!fs.existsSync(path.join(repoRoot, entry.expected, golden))) errors.push(`${entry.id}: missing ${golden}`);
  }
  const result = resultById.get(entry.id);
  if (!result) {
    errors.push(`${entry.id}: missing differential result`);
    continue;
  }
  for (const [engine, policy] of Object.entries(entry.engines)) {
    const engineResult = result.engines.find((item) => item.engine === engine);
    if (policy === "required" && engineResult?.state !== "passed") errors.push(`${entry.id}:${engine}: required engine is ${engineResult?.state ?? "missing"}`);
    if (policy === "deferred" && engineResult?.state !== "not_run_deferred") errors.push(`${entry.id}:${engine}: deferred engine was not fail-closed`);
    if (policy === "unsupported" && engineResult?.state !== "not_run_unsupported") errors.push(`${entry.id}:${engine}: unsupported engine was not fail-closed`);
  }
}

const l6Categories = new Set(hardening.representatives.filter((item) => item.status === "passed").map((item) => item.category));
for (const category of ["evaluator", "parser", "effect", "integration_concurrency"]) {
  if (!l6Categories.has(category)) errors.push(`missing L6 category: ${category}`);
}
for (const representative of hardening.representatives) {
  const entry = manifest.entries.find((candidate) => candidate.id === representative.sample);
  if (entry?.maturity !== "L6") errors.push(`${representative.sample}: hardening representative is not L6`);
}

const catalogRule = catalog.rules.find((rule) => rule.prefix === "tests/integration/language/inputs/");
if (catalogRule?.disposition === "archive_historical") errors.push("catalog still archives language-impl-samples");
if (catalogRule?.validation_level !== "run") errors.push("catalog validation_level must be run");
const suite = suites.owners.find((owner) => owner.id === catalogRule?.owner);
if (suite?.minimum_validation !== "run") errors.push("suite minimum_validation must be run");
if (suite?.command !== "dev/examples/run_examples.sh --suite language_impl_samples") errors.push("suite command is not canonical");

const report = {
  schema_version: 1,
  generated_at: new Date().toISOString(),
  manifest_entries: manifest.entries.length,
  minimum_l4: manifest.entries.filter((entry) => Number(entry.maturity.slice(1)) >= 4).length,
  aot_passed: manifest.entries.filter((entry) => resultById.get(entry.id)?.engines.find((engine) => engine.engine === "aot")?.state === "passed").length,
  required_engines: manifest.entries.flatMap((entry) => Object.entries(entry.engines).filter(([, policy]) => policy === "required")).length,
  required_engines_passed: manifest.entries.flatMap((entry) => Object.entries(entry.engines).filter(([, policy]) => policy === "required").map(([engine]) => resultById.get(entry.id)?.engines.find((item) => item.engine === engine)?.state)).filter((state) => state === "passed").length,
  l6_categories: [...l6Categories].sort(),
  catalog_role: catalogRule?.role ?? null,
  catalog_disposition: catalogRule?.disposition ?? null,
  suite_command: suite?.command ?? null,
  errors,
};
fs.mkdirSync(path.dirname(outputPath), { recursive: true });
fs.writeFileSync(outputPath, `${JSON.stringify(report, null, 2)}\n`);
console.log(JSON.stringify({ errors: errors.length, output: path.relative(repoRoot, outputPath), ...report }));
process.exit(errors.length === 0 ? 0 : 1);
