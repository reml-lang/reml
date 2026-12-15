import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(scriptDirectory, "../../../..");
const reml = process.env.REML_BIN || resolve(repoRoot, "tools/reml/target/debug/reml");
const source = process.argv[2] ? resolve(process.argv[2]) : resolve(repoRoot, "compiler/frontend/tests/cli_examples/add.reml");
const exchange = await mkdtemp(join(tmpdir(), "reml-ide-differential-"));

try {
  const inspection = JSON.parse((await execFileAsync(reml, ["engine", "inspect", "--output", "json"])).stdout);
  for (const engine of ["aot", "llvm_jit", "mir"]) {
    const descriptor = inspection.engines.find((item) => item.engine === engine);
    assert.equal(descriptor?.run_supported, true, `${engine} must be available for the 3-way differential gate`);
  }

  const outcomes = {};
  for (const engine of ["aot", "llvm_jit", "mir"]) {
    const outcomePath = join(exchange, `${engine}.json`);
    const args = ["run", "--engine", engine, "--profile", "normal", "--outcome", outcomePath];
    if (engine === "llvm_jit") {
      args.push("--capability", "jit", "--jit-isolation", "executor");
    }
    args.push(source);
    await execFileAsync(reml, args, { maxBuffer: 16 * 1024 * 1024 });
    outcomes[engine] = JSON.parse(await readFile(outcomePath, "utf8"));
  }

  const semantic = (outcome) => ({
    termination: outcome.termination,
    exit_status: outcome.exit_status,
    stdout: outcome.stdout,
    stderr: outcome.stderr,
    diagnostics: outcome.diagnostics.map((item) => ({ code: item.code, message: item.message })),
  });
  assert.deepEqual(semantic(outcomes.llvm_jit), semantic(outcomes.aot));
  assert.deepEqual(semantic(outcomes.mir), semantic(outcomes.aot));

  const reportDirectory = resolve(repoRoot, "reports/build-artifacts/ide-execution-engines");
  await mkdir(reportDirectory, { recursive: true });
  await writeFile(join(reportDirectory, "differential-summary.json"), `${JSON.stringify({
    schema: "reml.ide.execution-differential/1",
    source,
    engines: Object.fromEntries(Object.entries(outcomes).map(([engine, outcome]) => [engine, semantic(outcome)])),
    divergence_count: 0,
  }, null, 2)}\n`);
  console.log("execution engine differential: divergence_count=0");
} finally {
  await rm(exchange, { recursive: true, force: true });
}
