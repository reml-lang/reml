import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { spawnSync } from "node:child_process";

import { captureEvidence, checkEvidence } from "../rrcr_evidence.mjs";

function fixtureRepository() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "rrcr-evidence-"));
  spawnSync("git", ["init", "-q", root], { stdio: "inherit" });
  spawnSync("git", ["-C", root, "config", "user.email", "rrcr@example.invalid"]);
  spawnSync("git", ["-C", root, "config", "user.name", "RRCR Test"]);
  for (const file of ["fixture.reml", "contract.json", "compiler", "provider", "dependency.rs"]) {
    fs.writeFileSync(path.join(root, file), `${file}\n`);
  }
  spawnSync("git", ["-C", root, "add", "."]);
  spawnSync("git", ["-C", root, "commit", "-qm", "fixture"]);
  return root;
}

function seal(root) {
  return captureEvidence({
    repoRoot: root,
    profile: "debug",
    target: "test-target",
    inputs: {
      fixture: ["fixture.reml"],
      contract: ["contract.json"],
      compiler: ["compiler"],
      provider: ["provider"],
      dependency: ["dependency.rs"],
    },
  });
}

test("変更のない証拠はfreshである", () => {
  const root = fixtureRepository();
  assert.equal(checkEvidence(seal(root), { repoRoot: root }).status, "passed");
});

for (const [label, file] of [
  ["provider差替え", "provider"],
  ["fixture変更", "fixture.reml"],
  ["依存source変更", "dependency.rs"],
]) {
  test(`${label}をstaleとして拒否する`, () => {
    const root = fixtureRepository();
    const evidence = seal(root);
    fs.appendFileSync(path.join(root, file), "changed\n");
    const result = checkEvidence(evidence, { repoRoot: root });
    assert.equal(result.status, "stale");
    assert.ok(result.stale.some((entry) => entry.actual?.path === file));
  });
}

test("依存source削除をstaleとして拒否する", () => {
  const root = fixtureRepository();
  const evidence = seal(root);
  fs.unlinkSync(path.join(root, "dependency.rs"));
  const result = checkEvidence(evidence, { repoRoot: root });
  assert.equal(result.status, "stale");
  assert.equal(result.stale.find((entry) => entry.actual?.path === "dependency.rs").actual.state, "missing");
});
