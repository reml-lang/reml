#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const repositoryRoot = path.resolve(import.meta.dirname, "../../..");
const input = path.resolve(
  repositoryRoot,
  process.argv[2] || "reports/api-naming-implementation-audit/20260721/runtime-registry-dump.json",
);
const checkedManifestPath = path.resolve(
  repositoryRoot,
  "compiler/contracts/data/stdlib_api_manifest.json",
);

if (process.argv[3]) {
  throw new Error(
    "このコマンドはaudit-onlyです。manifestの生成はcargo xtask stdlib-contract generateを使用してください。",
  );
}

if (!fs.existsSync(input)) {
  throw new Error(`registry dumpが存在しません: ${input}`);
}

const dump = JSON.parse(fs.readFileSync(input, "utf8"));
const entries = [];
const append = (category, surface) => {
  const sourcePath = surface.canonicalName;
  entries.push({
    category,
    sourcePath,
    ownerNamespace: surface.ownerNamespace,
    runtimeOwner: sourcePath.startsWith("std.")
      ? sourcePath.split(".").slice(0, 3).join(".")
      : "language.prelude",
  });
};

for (const surface of dump.valueSurfaces) {
  if (surface.role === "canonical_public") append("value", surface);
}
for (const surface of dump.typeSurfaces) append("type", surface);
for (const surface of dump.constructorSurfaces) append("constructor", surface);

entries.sort((left, right) =>
  `${left.category}:${left.sourcePath}`.localeCompare(
    `${right.category}:${right.sourcePath}`,
    "en",
    { numeric: true },
  ),
);

const duplicateKeys = entries
  .map((entry) => `${entry.category}:${entry.sourcePath}`)
  .filter((key, index, all) => all.indexOf(key) !== index);
if (duplicateKeys.length > 0) {
  throw new Error(`manifest keyが重複しています: ${[...new Set(duplicateKeys)].join(", ")}`);
}

const checkedManifest = JSON.parse(fs.readFileSync(checkedManifestPath, "utf8"));
const observedKeys = entries.map((entry) => `${entry.category}:${entry.sourcePath}`);
const checkedKeys = checkedManifest.entries.map(
  (entry) => `${entry.category}:${entry.sourcePath}`,
);
if (JSON.stringify(observedKeys) !== JSON.stringify(checkedKeys)) {
  throw new Error(
    "frontend registryとchecked canonical manifestが不一致です。authoring contractとprojectionを更新してください。",
  );
}

process.stdout.write(
  `${JSON.stringify({ mode: "audit-only", counts: checkedManifest.counts })}\n`,
);
