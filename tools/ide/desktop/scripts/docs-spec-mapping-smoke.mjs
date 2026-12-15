import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  docsSpecMappingSamples,
  namespaceSpecTarget,
  stdlibSpecTarget,
} from "../src/shared/docsSpecMapping.mjs";

const repoRoot = resolve(import.meta.dirname, "../../../..");
const targets = [];
const pages = JSON.parse(readFileSync(resolve(repoRoot, "docs/reference/pages.json"), "utf8"));
const references = new Set(Object.values(pages));

for (const qualifiedName of docsSpecMappingSamples.stdlib) {
  const target = stdlibSpecTarget(qualifiedName);
  assert(target, `missing stdlib mapping: ${qualifiedName}`);
  assert(references.has(target.path), `参照資料の対応表にありません: ${target.path}`);
  targets.push([qualifiedName, target]);
}

for (const file of references) {
  if (!/^libraries\/std\/[^/]+\/reference\.md$/.test(file)) continue;
  assert(targets.some(([, target]) => target.path === file), `IDE から開けない標準ライブラリの原稿: ${file}`);
}

for (const namespace of docsSpecMappingSamples.namespaces) {
  const target = namespaceSpecTarget(namespace);
  assert(target, `missing namespace mapping: ${namespace}`);
  targets.push([namespace, target]);
}

for (const [key, target] of targets) {
  const absolute = resolve(repoRoot, target.path);
  assert(existsSync(absolute), `文書が見つかりません: ${key} -> ${target.path}`);
}

console.log(`docs-spec-mapping-smoke ok mappings=${targets.length}`);

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}
