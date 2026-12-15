import assert from "node:assert/strict";
import { pathToFileURL } from "node:url";

const modulePath = process.argv[2];
if (!modulePath) {
  throw new Error("usage: node run-interop.mjs <transpiled-component.js>");
}

const component = await import(pathToFileURL(modulePath).href);
assert.equal(component.run(), 7);
assert.equal(component.echoInt(41n), 41n);
assert.equal(component.echoString("Reml Component 🦀"), "Reml Component 🦀");
assert.deepEqual(
  component.echoList(new BigInt64Array([1n, -2n, 3n, 5n, 8n])),
  new BigInt64Array([1n, -2n, 3n, 5n, 8n]),
);
assert.deepEqual(component.echoRecord({ x: 13n, y: 21n }), { x: 13n, y: 21n });
assert.deepEqual(component.echoVariant({ tag: "integer", val: 34n }), {
  tag: "integer",
  val: 34n,
});
assert.equal(component.echoOption(55n), 55n);
assert.equal(component.echoResult({ tag: "ok", val: 89n }), 89n);

let resultError;
try {
  component.echoResult({ tag: "err", val: 144n });
} catch (error) {
  resultError = error;
}
assert.equal(resultError?.payload, 144n);

console.log("PASS jco-node scalar/string/list/record/variant/option/result");
