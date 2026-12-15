import type {
  DiagnosticFreshness,
  DiagnosticOwnerState,
  LspDiagnosticItem,
  ProblemEntry,
  ProblemSource,
  TaskIssue,
  TaskIssueSeverity,
} from "../types";
import {
  DIAGNOSTIC_SCHEMA_ID,
  diagnosticCategoryFromCode,
  stringifyDiagnosticCode,
} from "../../../shared/diagnosticModel.mjs";

export function lspDiagnosticsToProblems(
  diagnosticsByUri: Record<string, LspDiagnosticItem[]>,
  stateByUri: Record<string, DiagnosticOwnerState>,
  fileUriToPath: (uri: string) => string,
): ProblemEntry[] {
  return Object.entries(diagnosticsByUri).flatMap(([uri, diagnostics]) =>
    diagnostics.map((diagnostic, index) => {
      const ownerState = stateByUri[uri];
      const code = stringifyDiagnosticCode(diagnostic.code);
      return {
        key: `lsp-${uri}-${index}`,
        uri,
        path: fileUriToPath(uri),
        source: "lsp" as const,
        sourceLabel: diagnostic.source ?? "LSP",
        freshness: ownerState?.freshness ?? "fresh",
        updatedAt: ownerState?.updatedAt ?? null,
        generation: ownerState?.generation ?? null,
        kind: code,
        diagnosticCode: code,
        diagnosticCategory: diagnosticCategoryFromCodeForTs(code, diagnostic.source),
        diagnosticSchema: DIAGNOSTIC_SCHEMA_ID,
        severity: diagnostic.severity,
        message: diagnostic.message,
        range: diagnostic.range,
      };
    }),
  );
}

export function taskIssuesToProblems({
  issues,
  source,
  sourceLabel,
  outputChannel,
  fallbackPath,
  freshness = "fresh",
  updatedAt = null,
  runId = null,
}: {
  issues: TaskIssue[];
  source: Extract<ProblemSource, "check" | "build" | "run">;
  sourceLabel: string;
  outputChannel: "check" | "build" | "run";
  fallbackPath?: string | null;
  freshness?: DiagnosticFreshness;
  updatedAt?: string | null;
  runId?: string | null;
}): ProblemEntry[] {
  return issues.map((issue, index) => {
    const path = issue.filePath || fallbackPath || "";
    const line = Math.max(0, (issue.line ?? 1) - 1);
    const character = Math.max(0, (issue.column ?? 1) - 1);
    return {
      key: `${source}-${runId ?? "no-run"}-${issue.stage}-${issue.kind}-${path}-${line}-${character}-${index}`,
      uri: path ? pathToFileUri(path) : "",
      path,
      source,
      sourceLabel,
      freshness,
      updatedAt,
      generation: null,
      taskStage: issue.stage,
      kind: issue.diagnosticCode ?? issue.kind,
      diagnosticCode: issue.diagnosticCode ?? null,
      diagnosticDomain: issue.diagnosticDomain ?? null,
      diagnosticCategory: issue.diagnosticCategory ?? null,
      diagnosticSchema: issue.diagnosticSchema ?? null,
      notes: issue.notes ?? null,
      expected: issue.expected ?? null,
      fixits: issue.fixits ?? null,
      severity: taskSeverityToLsp(issue.severity),
      message: issue.summary,
      detail: issue.detail,
      suggestion: issue.suggestion ?? null,
      outputChannel: issue.outputChannel ?? outputChannel,
      streamChannel: issue.streamChannel ?? null,
      runId,
      logLineStart: issue.logLineStart ?? null,
      logLineEnd: issue.logLineEnd ?? null,
      range: {
        start: { line, character },
        end: { line, character: character + 1 },
      },
    };
  });
}

export function dedupeProblems(problems: ProblemEntry[]) {
  return problems.filter((problem, index) => {
    return (
      problems.findIndex((candidate) => {
        return (
          candidate.source === problem.source &&
          candidate.kind === problem.kind &&
          candidate.message === problem.message &&
          candidate.path === problem.path &&
          candidate.range.start.line === problem.range.start.line &&
          candidate.range.start.character === problem.range.start.character
        );
      }) === index
    );
  });
}

function taskSeverityToLsp(severity: TaskIssueSeverity) {
  switch (severity) {
    case "warning":
      return 2;
    case "info":
      return 3;
    case "error":
    default:
      return 1;
  }
}

function diagnosticCategoryFromCodeForTs(code: unknown, domain?: unknown) {
  return (diagnosticCategoryFromCode as (code: unknown, domain?: unknown) => string | null)(
    code,
    domain,
  );
}

function pathToFileUri(path: string) {
  return `file://${path}`;
}
