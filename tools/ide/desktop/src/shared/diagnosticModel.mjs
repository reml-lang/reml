// @ts-nocheck

export const DIAGNOSTIC_SCHEMA_ID = "https://reml-lang.org/schemas/diagnostic-v4.schema.json";
export const PROJECT_INDEX_DIAGNOSTIC_SCHEMA_ID = "reml://ide/project-index-diagnostics";

export function normalizeDiagnosticSeverity(value) {
  if (typeof value === "number") {
    if (value === 2) {
      return { lsp: 2, task: "warning", label: "warning" };
    }
    if (value === 3 || value === 4) {
      return { lsp: value, task: "info", label: value === 4 ? "hint" : "info" };
    }
    return { lsp: 1, task: "error", label: "error" };
  }

  const normalized = typeof value === "string" ? value.trim().toLowerCase() : "";
  switch (normalized) {
    case "warning":
    case "warn":
      return { lsp: 2, task: "warning", label: "warning" };
    case "note":
    case "info":
      return { lsp: 3, task: "info", label: normalized || "info" };
    case "hint":
      return { lsp: 4, task: "info", label: "hint" };
    case "error":
    default:
      return { lsp: 1, task: "error", label: "error" };
  }
}

export function stringifyDiagnosticCode(code) {
  if (typeof code === "string" || typeof code === "number") {
    const text = String(code).trim();
    return text ? text : null;
  }
  return null;
}

export function isCompilerDiagnosticCode(code) {
  return typeof code === "string" && /^E[0-9]{4,5}$/.test(code);
}

export function diagnosticCategoryFromCode(code, domain = null) {
  const text = stringifyDiagnosticCode(code);
  if (text) {
    if (isCompilerDiagnosticCode(text)) {
      return "compiler";
    }
    const dottedPrefix = text.match(/^([A-Za-z][A-Za-z0-9_-]*)\./);
    if (dottedPrefix) {
      return dottedPrefix[1];
    }
  }
  return typeof domain === "string" && domain.trim() ? domain.trim() : null;
}

export function normalizeCompilerDiagnosticPayload(diagnostic, fallbackPath = null) {
  const message = typeof diagnostic?.message === "string" ? diagnostic.message.trim() : "";
  const code = stringifyDiagnosticCode(diagnostic?.code);
  const domain = typeof diagnostic?.domain === "string" && diagnostic.domain.trim()
    ? diagnostic.domain.trim()
    : null;
  const location = diagnostic?.location ?? diagnostic?.primary ?? {};
  const filePath = stringValue(location.file) ?? fallbackPath;
  const line = numberValue(location.line ?? location.start_line);
  const column = numberValue(location.column ?? location.start_col);
  const notes = diagnosticNotes(diagnostic?.notes);
  const expected = diagnosticExpected(diagnostic?.expected);

  return {
    code,
    domain,
    category: diagnosticCategoryFromCode(code, domain),
    severity: normalizeDiagnosticSeverity(diagnostic?.severity),
    message,
    filePath,
    line,
    column,
    notes,
    expected,
    fixits: Array.isArray(diagnostic?.fixits) ? diagnostic.fixits : [],
    schema: DIAGNOSTIC_SCHEMA_ID,
  };
}

function stringValue(value) {
  return typeof value === "string" && value.trim() ? value : null;
}

function numberValue(value) {
  if (typeof value === "number" && Number.isFinite(value)) {
    return value;
  }
  if (typeof value === "string" && value.trim()) {
    const parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

function stringArray(value) {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.filter((item) => typeof item === "string" && item.trim()).map((item) => item.trim());
}

function diagnosticNotes(value) {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((item) => {
    if (typeof item === "string" && item.trim()) {
      return [item.trim()];
    }
    if (item && typeof item === "object" && typeof item.message === "string" && item.message.trim()) {
      return [item.message.trim()];
    }
    return [];
  });
}

function diagnosticExpected(value) {
  if (Array.isArray(value)) {
    return stringArray(value);
  }
  if (!value || typeof value !== "object") {
    return [];
  }
  const labels = Array.isArray(value.expected_tokens)
    ? value.expected_tokens
        .map((item) => {
          if (!item || typeof item !== "object") {
            return null;
          }
          return stringValue(item.label) ?? stringValue(item.token);
        })
        .filter(Boolean)
    : [];
  if (labels.length > 0) {
    return labels;
  }
  return stringValue(value.message) ? [value.message.trim()] : [];
}
