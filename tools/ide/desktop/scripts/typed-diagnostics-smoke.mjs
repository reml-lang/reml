import {
  DIAGNOSTIC_SCHEMA_ID,
  diagnosticCategoryFromCode,
  isCompilerDiagnosticCode,
  normalizeCompilerDiagnosticPayload,
  normalizeDiagnosticSeverity,
} from "../src/shared/diagnosticModel.mjs";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const schema = JSON.parse(readFileSync(resolve("../../../compiler/frontend/schemas/diagnostic.schema.json"), "utf8"));
assert(schema.$id === DIAGNOSTIC_SCHEMA_ID, "diagnostic schema id should match shared model");
assert(
  schema.definitions?.Diagnostic?.properties?.code?.pattern?.includes("\\."),
  "diagnostic schema should accept dotted compiler diagnostic codes",
);
assert(schema.definitions?.Diagnostic?.properties?.schema_version, "schema should include diagnostic schema_version");
assert(schema.definitions?.Diagnostic?.properties?.primary, "schema should include primary span");
assert(schema.definitions?.Diagnostic?.properties?.extensions, "schema should include diagnostic extensions");

const schemaShapedEnvelope = {
  diagnostics: [
    {
      code: "E1001",
      domain: "parser",
      severity: "warning",
      message: "expected expression",
      location: {
        file: "/workspace/main.reml",
        line: 12,
        column: 7,
        end_line: 12,
        end_column: 8,
      },
      notes: ["inside function body"],
      expected: ["expression"],
      fixits: [
        {
          kind: "insert",
          range: {
            start: { line: 11, character: 6 },
            end: { line: 11, character: 6 },
          },
          text: "0",
        },
      ],
    },
  ],
};
validateDiagnosticSchemaEnvelope(schemaShapedEnvelope);

const compilerDiagnostic = normalizeCompilerDiagnosticPayload(schemaShapedEnvelope.diagnostics[0]);

const compilerGolden = JSON.parse(
  readFileSync(resolve("../../../libraries/std/diagnostics/tests/examples/pipeline_branch.expected.diagnostic.json"), "utf8"),
);
const realCompilerDiagnostic = compilerGolden.diagnostics?.[0];
assert(realCompilerDiagnostic, "expected real compiler diagnostic fixture");
validateDiagnosticSchemaEnvelope({ diagnostics: [realCompilerDiagnostic] });
const normalizedCompilerGolden = normalizeCompilerDiagnosticPayload(realCompilerDiagnostic);

assert(
  normalizedCompilerGolden.code === "effects.contract.stage_mismatch",
  `unexpected real compiler diagnostic code: ${normalizedCompilerGolden.code}`,
);
assert(normalizedCompilerGolden.category === "effects", "dotted real compiler code should map to effects category");
assert(normalizedCompilerGolden.domain === "effects", "real compiler diagnostic domain should be preserved");
assert(normalizedCompilerGolden.notes.length > 0, "real compiler diagnostic note messages should be normalized");
assert(normalizedCompilerGolden.expected.length > 0, "real compiler diagnostic expected tokens should be normalized");
assert(normalizedCompilerGolden.filePath?.endsWith("pipeline_branch.reml"), "real compiler location should be preserved");

const legacyCompilerDiagnostic = normalizeCompilerDiagnosticPayload({
  code: "E1001",
  domain: "parser",
  severity: "warning",
  message: "expected expression",
  location: {
    file: "/workspace/main.reml",
    line: 12,
    column: 7,
  },
  notes: ["inside function body"],
  expected: ["expression"],
  fixits: [{ label: "insert expression" }],
});

assert(compilerDiagnostic.schema === DIAGNOSTIC_SCHEMA_ID, "schema id should match diagnostics schema");
assert(compilerDiagnostic.code === "E1001", "compiler diagnostic code should be preserved");
assert(compilerDiagnostic.category === "compiler", "E-prefixed compiler code should map to compiler category");
assert(compilerDiagnostic.domain === "parser", "domain should be preserved");
assert(compilerDiagnostic.severity.lsp === 2, "warning should map to LSP warning");
assert(compilerDiagnostic.severity.task === "warning", "warning should map to task warning");
assert(compilerDiagnostic.filePath === "/workspace/main.reml", "location file should map to file path");
assert(compilerDiagnostic.line === 12, "location line should be preserved");
assert(compilerDiagnostic.column === 7, "location column should be preserved");
assert(compilerDiagnostic.notes[0] === "inside function body", "notes should be preserved");
assert(compilerDiagnostic.expected[0] === "expression", "expected entries should be preserved");
assert(compilerDiagnostic.fixits.length === 1, "fixits should be preserved");
assert(legacyCompilerDiagnostic.fixits.length === 1, "legacy compiler fixture fixits should be preserved");

assert(isCompilerDiagnosticCode("E99999"), "E99999 should be a compiler diagnostic code");
assert(!isCompilerDiagnosticCode("parser.expected-token"), "dotted LSP code should not be compiler code");
assert(
  diagnosticCategoryFromCode("import.alias_conflict", null) === "import",
  "dotted code should map to prefix category",
);
assert(normalizeDiagnosticSeverity("note").task === "info", "note should map to task info");
assert(normalizeDiagnosticSeverity(4).label === "hint", "LSP severity 4 should map to hint label");

console.log("typed-diagnostics-smoke ok compiler=E1001 projectIndex=import.alias_conflict");

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

function validateDiagnosticSchemaEnvelope(envelope) {
  assert(envelope && typeof envelope === "object", "diagnostic envelope must be an object");
  assert(Array.isArray(envelope.diagnostics), "diagnostic envelope requires diagnostics[]");
  for (const diagnostic of envelope.diagnostics) {
    assert(["error", "warning", "info", "hint"].includes(diagnostic.severity), "severity must match schema enum");
    assert(typeof diagnostic.message === "string" && diagnostic.message.length > 0, "message is required");
    assert(
      !diagnostic.code || /^(E[0-9]{4,5}|[a-z][a-z0-9_-]*(\.[a-z][a-z0-9_-]*)+)$/.test(diagnostic.code),
      "compiler code must match schema pattern",
    );
    validateLocation(diagnostic.location);
    if (diagnostic.schema_version) {
      assert(typeof diagnostic.schema_version === "string", "schema_version must be a string");
    }
    if (diagnostic.primary) {
      validatePrimarySpan(diagnostic.primary);
    }
    if (diagnostic.secondary) {
      assert(Array.isArray(diagnostic.secondary), "secondary must be an array");
    }
    if (diagnostic.extensions?.["diagnostic.v2"]?.codes) {
      assert(Array.isArray(diagnostic.extensions["diagnostic.v2"].codes), "diagnostic.v2 codes must be an array");
    }
    if (diagnostic.notes) {
      assert(Array.isArray(diagnostic.notes), "notes must be an array");
      for (const note of diagnostic.notes) {
        assert(
          typeof note === "string" || (note && typeof note === "object" && typeof note.message === "string"),
          "notes entries must be strings or objects with message",
        );
      }
    }
    if (diagnostic.expected) {
      assert(
        Array.isArray(diagnostic.expected) ||
          (typeof diagnostic.expected === "object" &&
            (typeof diagnostic.expected.message === "string" || Array.isArray(diagnostic.expected.expected_tokens))),
        "expected must be string[] or expected summary object",
      );
    }
    for (const fixit of diagnostic.fixits ?? []) {
      assert(["insert", "replace", "delete"].includes(fixit.kind), "fixit kind must match schema enum");
      assert(fixit.range?.start && fixit.range?.end, "fixit range requires start/end");
      assert(Number.isInteger(fixit.range.start.line), "fixit start line must be integer");
      assert(Number.isInteger(fixit.range.start.character), "fixit start character must be integer");
    }
  }
}

function validateLocation(location) {
  assert(location && typeof location === "object", "location is required");
  assert(typeof location.file === "string" && location.file.length > 0, "location.file is required");
  for (const key of ["line", "column", "end_line", "end_column"]) {
    assert(Number.isInteger(location[key]) && location[key] >= 1, `location.${key} must be 1-indexed integer`);
  }
}

function validatePrimarySpan(primary) {
  assert(primary && typeof primary === "object", "primary span must be an object");
  assert(typeof primary.file === "string" && primary.file.length > 0, "primary.file is required");
  for (const key of ["start_line", "start_col", "end_line", "end_col"]) {
    assert(Number.isInteger(primary[key]) && primary[key] >= 1, `primary.${key} must be 1-indexed integer`);
  }
}
