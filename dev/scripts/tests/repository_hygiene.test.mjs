import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";

test("CI のファイル名パターンを末尾まで照合し、該当するファイルがない場合は拒否する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-workflow-paths-"));
  try {
    execFileSync("git", ["init", "--quiet", root]);
    const dir = path.join(root, "dev/scripts/repository_hygiene");
    fs.mkdirSync(dir, { recursive: true });
    for (const name of ["check.mjs", "policy.json"]) {
      fs.copyFileSync(new URL("../repository_hygiene/" + name, import.meta.url), path.join(dir, name));
    }
    fs.mkdirSync(path.join(root, ".github/workflows"), { recursive: true });
    fs.mkdirSync(path.join(root, "spec/failure"), { recursive: true });
    fs.writeFileSync(path.join(root, ".github/workflows/test.yml"),
      'on:\n  push:\n    paths: ["spec/failure/try*.reml", "spec/failure/**"]\n');
    const check = () => spawnSync(process.execPath, [path.join(dir, "check.mjs")], { encoding: "utf8" });
    fs.writeFileSync(path.join(root, "spec/failure/try"), "");
    const rejected = check();
    assert.equal(rejected.status, 1);
    assert.deepEqual(JSON.parse(rejected.stdout).findings.map(f => f.path), ["spec/failure/try*.reml"]);
    fs.writeFileSync(path.join(root, "spec/failure/try-block.reml"), "");
    assert.equal(check().status, 0);
    const workflow = path.join(root, ".github/workflows/test.yml");
    fs.writeFileSync(workflow, "run: cargo xtask test spec/effects\n");
    assert.equal(check().status, 1);
    fs.mkdirSync(path.join(root, "spec/control"));
    fs.writeFileSync(path.join(root, "spec/control/effects.md"), "");
    assert.equal(check().status, 0);
    fs.writeFileSync(workflow, "run: cat spec/effects\n");
    assert.equal(check().status, 1);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
