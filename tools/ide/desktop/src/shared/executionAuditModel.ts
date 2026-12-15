const SECRET_AUDIT_KEY = /^(stdin|payload|secret|token|password|environment|env|value)$/i;

export function redactExecutionAuditValue(value: unknown): unknown {
  if (Array.isArray(value)) {
    return value.map(redactExecutionAuditValue);
  }
  if (!value || typeof value !== "object") {
    return value;
  }
  return Object.fromEntries(Object.entries(value as Record<string, unknown>).map(([key, item]) => [
    key,
    SECRET_AUDIT_KEY.test(key) ? "[redacted]" : redactExecutionAuditValue(item),
  ]));
}
