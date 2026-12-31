#!/usr/bin/env node

import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../..");
const defaultCases = [
  ["compiler/frontend/schemas/canonical-language-profile.schema.json", "tests/examples/schema/canonical-language-profile-v1.json"],
  ["compiler/frontend/schemas/canonical-language-profile.schema.json", "compiler/contracts/data/canonical_language_profile_v1.json"],
  ["tools/reml/schemas/canonical-migration-report.schema.json", "tests/examples/schema/canonical-migration-report-v1.json"],
  ["compiler/frontend/schemas/diagnostic.schema.json", "libraries/std/diagnostics/tests/examples/pipeline_branch.expected.diagnostic.json"],
  ["compiler/frontend/schemas/diagnostic.schema.json", "tests/examples/schema/diagnostic-v4.json"],
  ["compiler/execution/schemas/conductor-dependency-graph.schema.json", "tests/examples/schema/conductor-dependency-graph.json"],
  ["compiler/execution/schemas/execution-graph.schema.json", "tests/examples/schema/execution-graph-v1.json"],
  ["tools/ide/schemas/ide-run-configurations.schema.json", "tests/examples/schema/ide-run-configurations.json"],
  ["tools/reml/schemas/remlc-metrics.schema.json", "tests/examples/schema/remlc-metrics.json"],
  ["tools/ide/schemas/editor-measurement.schema.json", "tests/examples/schema/editor-measurement.json"],
  ["tools/ide/schemas/editor-measurement-summary.schema.json", "tests/examples/schema/editor-measurement-summary.json"],
  ["tools/ide/schemas/editor-measurement-v3.schema.json", "tests/examples/schema/editor-measurement-v3.json"],
  ["tools/ide/schemas/editor-measurement-summary-v3.schema.json", "tests/examples/schema/editor-measurement-summary-v3.json"],
  ["tools/ide/schemas/editor-workload.schema.json", "tests/examples/schema/editor-workload.json"],
  ["tools/ide/schemas/editor-resource-snapshot.schema.json", "tests/examples/schema/editor-resource-snapshot.json"],
  ["tools/ide/schemas/editor-resource-snapshot-v3.schema.json", "tests/examples/schema/editor-resource-snapshot-v3.json"],
  ["tools/reml/schemas/reml-cli-surface.schema.json", "tests/examples/schema/reml-cli-surface.json"],
  ["tools/reml/schemas/run-artifact-metadata.schema.json", "tests/examples/schema/run-artifact-metadata.json"],
  ["tools/reml/schemas/target-profile.schema.json", "tests/examples/schema/target-profile.json"],
  ["tools/reml/schemas/test-report.schema.json", "tests/examples/schema/test-report.json"],
  ["tools/reml/schemas/test-report.schema.json", "tests/examples/schema/test-report-v1-old-writer.json"],
  ["tools/reml/schemas/test-event.schema.json", "tests/examples/schema/test-event-v1.json"],
  ["tools/reml/schemas/test-discovery.schema.json", "tests/examples/schema/test-discovery-v1.json"],
  ["tools/reml/schemas/test-event-v2.schema.json", "tests/examples/schema/test-event-v2.json"],
  ["tools/reml/schemas/test-report-v2.schema.json", "tests/examples/schema/test-report-v2.json"],
  ["tools/reml/schemas/test-run-error.schema.json", "tests/examples/schema/test-run-error-v1.json"],
  ["tools/fmt/schemas/formatter-report.schema.json", "tests/examples/schema/formatter-report.json"],
  ["tools/reml/schemas/reml-lock.schema.json", "tests/examples/schema/reml-lock.json"],
  ["tools/reml/schemas/publish-request.schema.json", "tests/examples/schema/publish-request.json"],
  ["tools/reml/schemas/publish-receipt.schema.json", "tests/examples/schema/publish-receipt.json"],
  ["tools/reml/schemas/plugin-bundle-registration.schema.json", "tests/examples/schema/plugin-bundle-registration.json"],
  ["tools/reml/schemas/plugin-bundle-registration.schema.json", "tests/examples/schema/plugin-bundle-registration-ed25519.json"],
  ["tools/reml/schemas/plugin-install-response.schema.json", "tests/examples/schema/plugin-install-response.json"],
  ["tools/reml/schemas/plugin-trust-store.schema.json", "tests/examples/schema/plugin-trust-store.json"],
  ["compiler/frontend/schemas/dsl-export-descriptor.schema.json", "tests/examples/schema/dsl-export-descriptor.json"],
  ["tools/lsp/schemas/embedding-map.schema.json", "tests/examples/schema/embedding-map.json"],
  ["tests/integration/language/schemas/language-impl-samples-manifest.schema.json", "tests/integration/language/inputs/manifest.json"],
  ["runtime/hosts/wasi/schemas/wasm-artifact-manifest.schema.json", "tests/examples/schema/wasm-artifact-manifest.json"],
  ["runtime/hosts/wasi/schemas/wasi-capability-manifest.schema.json", "tests/examples/schema/wasi-capability-manifest.json"],
  ["runtime/hosts/wasi/schemas/wasi-capability-profile-v2.schema.json", "tests/examples/schema/wasi-capability-profile-v2.json"],
  ["compiler/execution/schemas/execution-engine-descriptors-v2.schema.json", "tests/examples/schema/execution-engine-descriptors-v2.json"],
  ["compiler/execution/schemas/execution-outcome-v2.schema.json", "tests/examples/schema/execution-outcome-v2.json"],
  ["compiler/backend/wasm/schemas/browser-source-map-v2.schema.json", "tests/examples/schema/browser-source-map-v2.json"],
  ["dev/release/schemas/promotion-request.schema.json", "tests/examples/schema/promotion-positive.json"],
  ["dev/release/schemas/promotion-decision.schema.json", "tests/examples/schema/promotion-decision-positive.json"],
  ["tools/reml/schemas/architecture-policy.schema.json", "tests/examples/spec-gap-closure/program-design/positive/architecture-policy.json"],
  ["tools/reml/schemas/architecture-report.schema.json", "tests/examples/schema/architecture-report.json"],
  ["tools/reml/schemas/measurement-report.schema.json", "tests/examples/schema/measurement-report.json"],
  ["dev/release/schemas/promotion-request-v2.schema.json", "tests/examples/schema/promotion-v2-unknown.json"],
  ["dev/release/schemas/promotion-decision-v2.schema.json", "tests/examples/schema/promotion-decision-v2-unknown.json"],
  ["tools/reml/schemas/program-design-evidence-bundle.schema.json", "tests/examples/schema/program-design-evidence-bundle.json"],
  ["compiler/contracts/schemas/stdlib-typed-contract-projection.schema.json", "compiler/contracts/data/stdlib_typed_contract_projection.json"],
  ["compiler/contracts/schemas/stdlib-route-coverage.schema.json", "compiler/contracts/data/stdlib_route_coverage.json"],
  ["compiler/frontend/schemas/trait-code-artifact.schema.json", "tests/examples/schema/trait-code-artifact.json"],
  ["tools/lsp/schemas/trait-lsp-source-unavailable.schema.json", "tests/examples/schema/trait-lsp-source-unavailable.json"],
  ["libraries/std/parse/schemas/std-parse-evidence.schema.json", "tests/examples/schema/std-parse-evidence-v1.json"],
  ["compiler/frontend/schemas/semantic-query.schema.json", "tests/examples/schema/semantic-query-v1.json"],
  ["compiler/frontend/schemas/fixed-integer-semantics.schema.json", "tests/examples/schema/fixed-integer-semantics-v1.json"],
];
const defaultInvalidCases = [
  ["compiler/frontend/schemas/canonical-language-profile.schema.json", "tests/examples/schema/canonical-language-profile-v1.invalid-unknown-role.json"],
  ["tools/reml/schemas/test-discovery.schema.json", "tests/examples/schema/test-discovery-v1.invalid.json"],
  ["compiler/frontend/schemas/semantic-query.schema.json", "tests/examples/schema/semantic-query-v1.invalid-schema.json"],
];
const arguments_ = process.argv.slice(2);
if (arguments_.length !== 0 && arguments_.length !== 2) {
  console.error("usage: validate-schemas.mjs [SCHEMA JSON]");
  process.exit(2);
}
const cases = arguments_.length === 2 ? [[arguments_[0], arguments_[1]]] : defaultCases;
const invalidCases = arguments_.length === 0 ? defaultInvalidCases : [];

let failures = 0;
for (const [schemaRelative, fixtureRelative] of cases) {
  const schemaPath = resolve(root, schemaRelative);
  const fixturePath = resolve(root, fixtureRelative);
  const schema = readJson(schemaPath);
  const fixture = readJson(fixturePath);
  const errors = validate(schema, fixture, {
    schemaPath,
    rootSchema: schema,
    dataPath: "$",
  });
  if (errors.length === 0) {
    console.log(`PASS ${schemaRelative} <- ${fixtureRelative}`);
  } else {
    failures += 1;
    console.error(`FAIL ${schemaRelative} <- ${fixtureRelative}`);
    for (const error of errors) console.error(`  ${error}`);
  }
}

for (const [schemaRelative, fixtureRelative] of invalidCases) {
  const schemaPath = resolve(root, schemaRelative);
  const fixturePath = resolve(root, fixtureRelative);
  const schema = readJson(schemaPath);
  const fixture = readJson(fixturePath);
  const errors = validate(schema, fixture, {
    schemaPath,
    rootSchema: schema,
    dataPath: "$",
  });
  if (errors.length > 0) {
    console.log(`PASS-INVALID ${schemaRelative} <- ${fixtureRelative}`);
  } else {
    failures += 1;
    console.error(`FAIL-INVALID ${schemaRelative} <- ${fixtureRelative}: fixture unexpectedly passed`);
  }
}

if (failures > 0) process.exit(1);
console.log(`schema documents: ${cases.length} valid and ${invalidCases.length} invalid fixtures passed, 0 failed`);

function readJson(path) {
  return JSON.parse(readFileSync(path, "utf8"));
}

function validate(schema, value, context) {
  if (schema === true) return [];
  if (schema === false) return [`${context.dataPath}: schema forbids this value`];
  if (!schema || typeof schema !== "object") return [];

  if (schema.$ref) {
    const resolved = resolveReference(schema.$ref, context);
    return validate(resolved.schema, value, {
      schemaPath: resolved.schemaPath,
      rootSchema: resolved.rootSchema,
      dataPath: context.dataPath,
    });
  }

  const errors = [];

  if (Array.isArray(schema.oneOf)) {
    const results = schema.oneOf.map((entry) => validate(entry, value, context));
    if (results.filter((errors) => errors.length === 0).length !== 1) {
      return [`${context.dataPath}: must match exactly one oneOf branch`];
    }
  }
  if (Array.isArray(schema.anyOf)) {
    const results = schema.anyOf.map((entry) => validate(entry, value, context));
    if (!results.some((errors) => errors.length === 0)) {
      return [`${context.dataPath}: must match at least one anyOf branch`];
    }
  }
  if (Array.isArray(schema.allOf)) {
    for (const entry of schema.allOf) {
      errors.push(...validate(entry, value, context));
    }
  }

  if (schema.if) {
    const conditionMatches = validate(schema.if, value, context).length === 0;
    if (conditionMatches && schema.then) errors.push(...validate(schema.then, value, context));
    if (!conditionMatches && schema.else) errors.push(...validate(schema.else, value, context));
  }

  if (Object.hasOwn(schema, "const") && !deepEqual(schema.const, value)) {
    errors.push(`${context.dataPath}: value does not match const`);
  }
  if (schema.type && !matchesType(schema.type, value)) {
    return [`${context.dataPath}: expected type ${JSON.stringify(schema.type)}`];
  }
  if (schema.enum && !schema.enum.some((entry) => deepEqual(entry, value))) {
    errors.push(`${context.dataPath}: value is not in enum`);
  }
  if (typeof value === "string") {
    if (schema.minLength !== undefined && value.length < schema.minLength) {
      errors.push(`${context.dataPath}: string is shorter than ${schema.minLength}`);
    }
    if (schema.pattern && !new RegExp(schema.pattern).test(value)) {
      errors.push(`${context.dataPath}: string does not match ${schema.pattern}`);
    }
  }
  if (typeof value === "number") {
    if (schema.minimum !== undefined && value < schema.minimum) {
      errors.push(`${context.dataPath}: number is below ${schema.minimum}`);
    }
    if (schema.maximum !== undefined && value > schema.maximum) {
      errors.push(`${context.dataPath}: number is above ${schema.maximum}`);
    }
  }
  if (Array.isArray(value)) {
    if (schema.minItems !== undefined && value.length < schema.minItems) {
      errors.push(`${context.dataPath}: array has fewer than ${schema.minItems} items`);
    }
    if (schema.items) {
      value.forEach((item, index) => {
        errors.push(...validate(schema.items, item, childContext(context, `[${index}]`)));
      });
    }
    if (schema.uniqueItems === true) {
      const encoded = value.map((item) => JSON.stringify(item));
      if (new Set(encoded).size !== encoded.length) {
        errors.push(`${context.dataPath}: array items are not unique`);
      }
    }
  }
  if (isObject(value)) {
    for (const key of schema.required ?? []) {
      if (!Object.hasOwn(value, key)) errors.push(`${context.dataPath}: missing required property ${key}`);
    }
    const properties = schema.properties ?? {};
    for (const [key, item] of Object.entries(value)) {
      if (Object.hasOwn(properties, key)) {
        errors.push(...validate(properties[key], item, childContext(context, `.${key}`)));
      } else if (schema.additionalProperties === false) {
        errors.push(`${context.dataPath}: unexpected property ${key}`);
      } else if (isObject(schema.additionalProperties)) {
        errors.push(...validate(schema.additionalProperties, item, childContext(context, `.${key}`)));
      }
    }
  }
  return errors;
}

function resolveReference(reference, context) {
  const [filePart, fragment = ""] = reference.split("#", 2);
  const schemaPath = filePart ? resolve(dirname(context.schemaPath), filePart) : context.schemaPath;
  const rootSchema = filePart ? readJson(schemaPath) : context.rootSchema;
  const schema = fragment
    ? fragment.split("/").filter(Boolean).reduce((node, part) => node[part.replaceAll("~1", "/").replaceAll("~0", "~")], rootSchema)
    : rootSchema;
  if (schema === undefined) throw new Error(`unresolved schema reference: ${reference}`);
  return { schema, schemaPath, rootSchema };
}

function matchesType(expected, value) {
  const variants = Array.isArray(expected) ? expected : [expected];
  return variants.some((type) => {
    if (type === "null") return value === null;
    if (type === "array") return Array.isArray(value);
    if (type === "object") return isObject(value);
    if (type === "integer") return Number.isInteger(value);
    if (type === "number") return typeof value === "number" && Number.isFinite(value);
    return typeof value === type;
  });
}

function childContext(context, suffix) {
  return { ...context, dataPath: `${context.dataPath}${suffix}` };
}

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function deepEqual(left, right) {
  return JSON.stringify(left) === JSON.stringify(right);
}
