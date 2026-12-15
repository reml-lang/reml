import { test } from "node:test";
import assert from "node:assert/strict";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { portableFixture } from "../../examples/fixture-paths.mjs";

test("作業コピーと Cargo 出力先を変更しても診断の保存値が一致する", () => {
  function sample(dir) {
    const root = path.resolve(dir);
    const target = path.resolve(dir + "-out");
    const src = path.join(root, "src", "test.reml");
    const exe = path.join(target, "debug", "reml_frontend");
    const input = {
      location: { file: src, line: 5 },
      message: "診断本文",
      args: ["--output", "json", src],
      audit: { "cli.program": exe },
      cli_command: exe + " --output json " + src,
      uri: pathToFileURL(src).href,
      "pipeline.id": "dsl://" + src,
    };
    const portable = portableFixture(input, root, target);
    assert.equal(input.location.file, src);
    assert.equal(portable.location.file, "src/test.reml");
    assert.equal(portable.cli_command, "compiler/frontend/target/debug/reml_frontend --output json src/test.reml");
    assert.equal(portable.audit["cli.program"], "compiler/frontend/target/debug/reml_frontend");
    assert.equal(portable["pipeline.id"], "dsl:///workspace/src/test.reml");
    assert.equal(portable.uri, "file:///workspace/src/test.reml");
    return portable;
  }
  assert.deepEqual(sample("checkout one"), sample("another/checkout"));
});

test("診断本文とルート名だけが一致する別ディレクトリには触れない", () => {
  const root = path.resolve("fixture");
  const record = { message: root + "/file", path: root + "-external/input" };
  assert.deepEqual(portableFixture(record, root), record);
});

test("配布用の実行ファイルは外部の配置先を保存しない", (t) => {
  const original = process.env.REML_FRONTEND;
  t.after(() => {
    if (original === undefined) delete process.env.REML_FRONTEND;
    else process.env.REML_FRONTEND = original;
  });
  const exe = path.resolve("staging area", "bin", "reml_frontend");
  process.env.REML_FRONTEND = exe;
  const result = portableFixture({ command: exe, cli_command: exe + " --output json" },
    path.resolve("project"), path.resolve("build"));
  assert.deepEqual(result, { command: "reml_frontend", cli_command: "reml_frontend --output json" });
});
