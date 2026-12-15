import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

export const documentRoots = {
  conformance: "tests/conformance/documents/spec/",
  compatibility: "tests/compatibility/documents/",
  regression: "compiler/frontend/tests/regression/documents/",
};

export function compareDocuments(rows, files, root) {
  const expected = new Map(rows.map((row) => [root + row.id, row]));
  if (expected.size !== rows.length || !expected.size) throw new Error("旧 ID が空または重複しています");
  const mismatches = [];
  for (const file of files) {
    const row = expected.get(file.path);
    if (!row) {
      mismatches.push(file.path);
      continue;
    }
    expected.delete(file.path);
    const aliases = file.compatibilityOccurrences.map((entry) => entry.aliasId).sort();
    if (row.parseComplete !== file.parseComplete || row.diagnosticCount !== file.diagnosticCount
        || JSON.stringify(row.aliases) !== JSON.stringify(aliases)) mismatches.push(file.path);
  }
  return [...mismatches, ...expected.keys()];
}

function main(args) {
  const cwd = path.resolve(import.meta.dirname, "../../..");
  const types = args.length ? args : ["compatibility", "regression"];
  const audit = process.env.REML_CORPUS_AUDIT;
  for (const type of types) {
    if (!["compatibility", "regression"].includes(type)) throw new Error("compatibility または regression を指定してください");
    const root = documentRoots[type];
    const rows = JSON.parse(fs.readFileSync(path.join(cwd, root.slice(0, -1) + ".json"), "utf8"));
    const command = audit ? [path.resolve(audit)] : [
      "cargo", "run", "--locked", "--quiet", "--manifest-path", "compiler/frontend/Cargo.toml",
      "--bin", "reml_corpus_audit", "--",
    ];
    const result = JSON.parse(execFileSync(command[0], [...command.slice(1), root], {
      cwd, encoding: "utf8", maxBuffer: 16 * 1024 * 1024,
    }));
    const failures = compareDocuments(rows, result.files, root);
    console.log(type, rows.length, "件、不一致", failures.length, "件");
    if (failures.length) {
      console.error(failures.join("\n"));
      process.exitCode = 1;
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
