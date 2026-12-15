import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";

import {
  auditFeaturePolicies,
  classifyExecution,
  commandFor,
  compareGolden,
  differentialProjection,
  enginePolicyState,
  parseFeatureRequirement,
  testEventProjection,
  RESULT_STATES,
} from "../run_language_impl_samples.mjs";

test("test event differentialは成功時のengine固有projectionを無視する", () => {
  assert.deepEqual(
    testEventProjection([{ case: "ok", status: "passed", engine: "mir", actual: "42" }]),
    [{ case: "ok", status: "passed", diagnostic_code: null, actual: null, expected: null, span: null }],
  );
});

function outcome(code = null) {
  return {
    termination: "internal_failure",
    diagnostics: code ? [{ code }] : [],
    audit: [],
  };
}

test("G1で要求する停止段階を独立分類する", () => {
  assert.equal(classifyExecution(outcome("execution.aot.frontend_failed")), "frontend_failed");
  assert.equal(classifyExecution(outcome("execution.aot.backend_failed")), "backend_failed");
  assert.equal(classifyExecution(outcome("execution.aot.link_failed")), "link_failed");
  assert.equal(classifyExecution(outcome("execution.mir.validation_failed")), "mir_validation_failed");
});

test("timeout、signal、unsupported、environment blockedを混同しない", () => {
  assert.equal(classifyExecution(null, { error: { code: "ETIMEDOUT" } }), "timed_out");
  assert.equal(classifyExecution(null, { signal: "SIGKILL" }), "signaled");
  assert.equal(classifyExecution(outcome("execution.engine.unavailable")), "unsupported");
  assert.equal(
    classifyExecution(outcome("execution.jit.executor_unavailable")),
    "environment_blocked",
  );
  assert.equal(
    classifyExecution(outcome("execution.jit.orc_unavailable")),
    "environment_blocked",
  );
  assert.equal(
    classifyExecution(null, {
      status: 1,
      stderr: "execution.jit.orc_unavailable: reml was built without the orc-jit feature\n",
    }),
    "environment_blocked",
  );
  assert.equal(classifyExecution(null, { error: { code: "ENOENT" } }), "environment_blocked");
  assert.equal(classifyExecution({ termination: "panicked", diagnostics: [], audit: [] }), "runtime_failed");
});

test("completed outcomeはgolden検証前の状態にする", () => {
  const completed = { termination: "exited", exit_status: 0, diagnostics: [], audit: [{ event: "execution.completed" }] };
  assert.equal(classifyExecution(completed, { status: 0 }), "executed_unverified");
});

test("completed auditがあってもsignalと非zero終了を成功扱いしない", () => {
  const audit = [{ event: "execution.completed" }];
  assert.equal(
    classifyExecution({ termination: "signaled", signal: 10, diagnostics: [], audit }),
    "runtime_failed",
  );
  assert.equal(
    classifyExecution({ termination: "exited", exit_status: 1, diagnostics: [], audit }),
    "runtime_failed",
  );
});

test("goldenはstdoutとexitを比較する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-language-impl-golden-"));
  const expected = path.join(root, "expected", "sample");
  fs.mkdirSync(expected, { recursive: true });
  fs.writeFileSync(path.join(expected, "stdout.txt"), "ok\n");
  fs.writeFileSync(path.join(expected, "exit.json"), '{"termination":"exited","status":0}\n');
  const entry = { expected: "expected/sample" };
  assert.deepEqual(compareGolden(root, entry, { termination: "exited", exit_status: 0, stdout: "ok\n" }).mismatches, []);
  assert.deepEqual(compareGolden(root, entry, { termination: "exited", exit_status: 3, stdout: "bad\n" }).mismatches, ["stdout", "exit_status"]);
});

test("differential projectionはtimingとartifact pathを含めない", () => {
  const projection = differentialProjection({
    termination: "exited", exit_status: 0, signal: null, stdout: "ok", stderr: "", diagnostics: [],
    timings: [{ stage: "execute", elapsed_ns: 1 }], artifact_directory: "/tmp/a",
  });
  assert.deepEqual(projection, {
    termination: "exited", exit_status: 0, signal: null, stdout: "ok", stderr: "", diagnostics: [],
  });
});

test("manifestのengine policyに従ってdeferredとunsupportedを実行しない", () => {
  const entry = { engines: { aot: "required", llvm_jit: "deferred", mir: "unsupported" } };
  assert.equal(enginePolicyState(entry, "aot"), null);
  assert.equal(enginePolicyState(entry, "llvm_jit"), "not_run_deferred");
  assert.equal(enginePolicyState(entry, "mir"), "not_run_unsupported");
});

test("result stateの語彙を固定する", () => {
  for (const state of ["passed", "frontend_failed", "backend_failed", "link_failed", "timed_out", "unsupported", "golden_mismatch", "semantic_divergence", "not_run_aot_gate", "not_run_deferred", "not_run_unsupported"]) {
    assert.ok(RESULT_STATES.includes(state));
  }
});

test("feature requirementをCLIへengine別に渡す", () => {
  const entry = {
    profile: "deterministic",
    experimental_effects: false,
    required_capabilities: [],
    required_features: { aot: [], llvm_jit: ["value.parser.handle.v1@1"], mir: [] },
    dependencies: [],
    source: "sample.reml",
    driver: null,
  };
  const command = commandFor("/repo", "bin/reml", entry, "llvm_jit", "/tmp/outcome.json");
  assert.deepEqual(command.slice(-3), ["--require-feature", "value.parser.handle.v1@1", "sample.reml"]);
  assert.deepEqual(parseFeatureRequirement("value.parser.handle.v1@1"), {
    id: "value.parser.handle.v1",
    minVersion: 1,
  });
});

test("deferred laneはdescriptor上のblocking featureを必須にする", () => {
  const manifest = {
    entries: [{
      id: "sample",
      engines: { aot: "required", llvm_jit: "deferred", mir: "unsupported" },
      required_features: {
        aot: ["value.parser.handle.v1@1"],
        llvm_jit: ["value.parser.handle.v1@1"],
        mir: [],
      },
    }],
  };
  const descriptors = {
    engines: [
      { engine: "aot", feature_capabilities: [{ id: "value.parser.handle.v1", version: 1, support: "supported" }] },
      { engine: "llvm_jit", feature_capabilities: [{ id: "value.parser.handle.v1", version: 1, support: "deferred" }] },
      { engine: "mir", feature_capabilities: [{ id: "value.parser.handle.v1", version: 1, support: "deferred" }] },
    ],
  };
  assert.deepEqual(auditFeaturePolicies(manifest, descriptors), []);
  manifest.entries[0].required_features.llvm_jit = [];
  assert.match(auditFeaturePolicies(manifest, descriptors)[0], /no deferred\/unsupported feature/);
});
