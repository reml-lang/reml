#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "../../..");
const inventoryPath = path.join(
  root,
  "spec/grammar/cases/conductor.tsv",
);
const rows = fs
  .readFileSync(inventoryPath, "utf8")
  .trimEnd()
  .split("\n")
  .slice(1)
  .map((line) => {
    const [file, classification, expectation] = line.split("\t");
    return { file, classification, expectation };
  });

const allowedLegacy = new Set(
  rows
    .filter(({ classification }) => classification === "retirement-negative")
    .map(({ file }) => file),
);
const failures = [];
const book = fs.readFileSync(path.join(root, "docs/books/programming/examples/manifest.csv"), "utf8").split(/\r?\n/);
for (const { file, classification, expectation } of rows) {
  if (!["migrated-current", "retirement-negative"].includes(classification)) failures.push(file);
  if (classification === "migrated-current" && expectation.startsWith("reject:")) {
    const fields = book.map((line) => line.split(",")).find((cols) => cols[2] === file);
    if (!fields || fields[6] !== expectation.slice(7)) failures.push(file);
  }
}

for (const { file, classification, expectation } of rows) {
  const absolute = path.join(root, file);
  if (!fs.existsSync(absolute)) {
    failures.push(`${file}: inventory target is missing`);
    continue;
  }
  const source = fs.readFileSync(absolute, "utf8");
  const hasLegacyDeclaration = /^\s*conductor\b/m.test(source);
  if (classification === "migrated-current" && hasLegacyDeclaration) {
    failures.push(`${file}: migrated-current still contains a conductor declaration`);
  }
  if (
    classification === "retirement-negative" &&
    (!hasLegacyDeclaration || expectation !== "reject:language.conductor.retired")
  ) {
    failures.push(`${file}: retirement-negative must contain old syntax and the stable rejection`);
  }
}

function walk(directory) {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const absolute = path.join(directory, entry.name);
    if (entry.isDirectory() && entry.name !== "target") {
      walk(absolute);
    } else if (entry.isFile() && entry.name.endsWith(".reml")) {
      const relative = path.relative(root, absolute).split(path.sep).join("/");
      const source = fs.readFileSync(absolute, "utf8");
      if (/^\s*conductor\b/m.test(source) && !allowedLegacy.has(relative)) {
        failures.push(`${relative}: unclassified conductor declaration`);
      }
    }
  }
}

for (const dir of ["tests/examples", "tests/conformance/documents", "spec", "libraries/std", "docs/books/programming/examples"]) walk(path.join(root, dir));

if (failures.length > 0) {
  for (const failure of failures) console.error(failure);
  process.exit(1);
}

console.log(
  `conductor corpus audit: PASS (${rows.length} classified, ${allowedLegacy.size} retirement negatives)`,
);
