import assert from "node:assert/strict";
import {
  parseRunConfigurations,
  serializeRunConfigurations,
  validateRunConfiguration,
} from "../src/shared/runConfigurationModel.ts";
import { redactExecutionAuditValue } from "../src/shared/executionAuditModel.ts";

const root = "/workspace";

const [v1] = parseRunConfigurations(JSON.stringify({
  configurations: [{ name: "legacy-v1", targetPath: "main.reml", args: ["one"] }],
}), root);
assert.equal(v1.engine, "aot");
assert.equal(v1.profile, "normal");
assert.equal(v1.targetPath, "/workspace/main.reml");

const originalV2 = JSON.stringify({
  version: 2,
  configurations: [{
    id: "legacy-v2",
    name: "legacy-v2",
    target_path: "src/main.reml",
    backend: "llvm",
    keep_artifacts: true,
  }],
});
const [v2] = parseRunConfigurations(originalV2, root);
assert.equal(v2.engine, "aot");
assert.equal(v2.profile, "normal");
assert.deepEqual(v2.engineOptions, { keepArtifacts: true });
assert.match(originalV2, /"version":2/);

const configurations = [
  { ...v2, id: "aot", engine: "aot", profile: "normal", engineOptions: { optimization: "2", keepArtifacts: true } },
  { id: "jit", name: "jit", targetPath: "/workspace/jit.reml", engine: "llvm_jit", profile: "normal", capabilities: ["jit"], engineOptions: { driver: "orc", isolation: "executor", materialization: "lazy" } },
  { id: "mir", name: "mir", targetPath: "/workspace/mir.reml", engine: "mir", profile: "deterministic", engineOptions: { maxSteps: 99, trace: true, deterministicSeed: 7 } },
];
for (const configuration of configurations) {
  assert.equal(validateRunConfiguration(configuration).valid, true);
}
const serialized = serializeRunConfigurations(configurations, root);
assert.equal(JSON.parse(serialized).version, 3);
assert.doesNotMatch(serialized, /"backend"/);
const roundTripped = parseRunConfigurations(serialized, root);
assert.deepEqual(roundTripped.map((configuration) => configuration.engine), ["aot", "llvm_jit", "mir"]);
assert.deepEqual(roundTripped.map((configuration) => configuration.profile), ["normal", "normal", "deterministic"]);
assert.deepEqual(roundTripped.map((configuration) => configuration.engineOptions), configurations.map((configuration) => configuration.engineOptions));

assert.throws(
  () => parseRunConfigurations(JSON.stringify({ version: 3, configurations: [{ name: "bad", target_path: "main.reml", engine: "unknown", profile: "normal" }] }), root),
  /engine/,
);
assert.equal(validateRunConfiguration({ id: "jit", name: "jit", targetPath: "jit.reml", engine: "llvm_jit", profile: "normal" }).valid, false);
assert.equal(validateRunConfiguration({ id: "const", name: "const", targetPath: "const.reml", engine: "mir", profile: "const", capabilities: ["console"] }).valid, false);
assert.deepEqual(
  redactExecutionAuditValue({ event: "host", payload: "private", nested: { token: "secret", steps: 2 } }),
  { event: "host", payload: "[redacted]", nested: { token: "[redacted]", steps: 2 } },
);

console.log("run configuration v3 smoke: ok");
