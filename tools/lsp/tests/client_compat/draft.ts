// 旧 CLI の保存例には primary の代わりに location がある。
// 元の診断を残したまま、試験用クライアントの読み込み境界で座標を補う。
type Draft = {
  schema_version?: string;
  primary?: unknown;
  location?: { file: string; line: number; column: number; endLine: number; endColumn: number };
  severity?: string;
  code?: string | null;
};

export function adaptDraft(entry: Draft) {
  const span = entry.location;
  if (entry.schema_version !== "2.0.0-draft" || entry.primary || !span) return entry;
  const levels: Record<string, number> = { error: 1, warning: 2, info: 3, hint: 4 };
  return {
    ...entry,
    codes: entry.code ? [entry.code] : [],
    severity: levels[entry.severity ?? ""],
    primary: {
      file: span.file,
      start_line: span.line,
      start_col: span.column,
      end_line: span.endLine,
      end_col: span.endColumn,
    },
  };
}
