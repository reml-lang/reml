import type {
  BuildRunResult,
  BuildStageResult,
  CheckResult,
  ExecutionTaskResult,
  ExecuteResult,
  TaskIssue,
  TaskIssueKind,
  TaskIssueStage,
} from "../types";
import {
  normalizeCompilerDiagnosticPayload,
  normalizeDiagnosticSeverity,
} from "../../../shared/diagnosticModel.mjs";

type CheckJsonDiagnostic = {
  code?: unknown;
  domain?: unknown;
  message?: unknown;
  severity?: unknown;
  notes?: unknown;
  expected?: unknown;
  fixits?: unknown;
  location?: {
    file?: unknown;
    line?: unknown;
    column?: unknown;
  };
  primary?: {
    file?: unknown;
    start_line?: unknown;
    start_col?: unknown;
  };
  structured_hints?: Array<{
    title?: unknown;
  }>;
};

export function deriveCheckIssues(result: CheckResult | null) {
  if (!result || result.success) {
    return [];
  }
  const structured = dedupeIssues(result.issues ?? []);
  if (structured.length > 0) {
    return structured;
  }

  const parsed = parseCheckJsonIssues(result);
  if (parsed.length > 0) {
    return parsed;
  }

  return dedupeIssues(extractTextIssues("check", result.stderr, result.stdout, result.exitCode));
}

export function deriveBuildIssues(result: BuildRunResult | null) {
  if (!result || result.success) {
    return [];
  }
  const structured = dedupeIssues(result.issues ?? []);
  if (structured.length > 0) {
    return structured;
  }

  const issues = [
    ...result.stages.flatMap((stage) => deriveStageIssues(stage)),
    ...(result.execution ? deriveExecuteIssues(result.execution) : []),
  ];
  return dedupeIssues(issues);
}

export function deriveRunIssues(result: BuildRunResult | null) {
  if (!result?.execution || result.execution.success) {
    return [];
  }
  const executionIssues = dedupeIssues(result.execution.issues ?? []);
  if (executionIssues.length > 0) {
    return executionIssues;
  }
  const structured = dedupeIssues(result.issues?.filter((issue) => issue.stage === "run") ?? []);
  if (structured.length > 0) {
    return structured;
  }
  return deriveExecuteIssues(result.execution);
}

export function deriveExecutionIssues(result: ExecutionTaskResult | null): TaskIssue[] {
  if (!result) {
    return [];
  }
  const structured = dedupeIssues(result.issues ?? []);
  if (structured.length > 0) {
    return structured;
  }
  return result.outcome.diagnostics.map((diagnostic) => ({
    kind: "execution_diagnostic",
    severity: "error",
    stage: "execute",
    summary: diagnostic.message.split("\n")[0] || diagnostic.code,
    detail: diagnostic.message,
    diagnosticCode: diagnostic.code,
    outputChannel: "run",
    streamChannel: "stderr",
  }));
}

export function deriveStageIssues(stage: BuildStageResult) {
  if (stage.success) {
    return [];
  }
  const structured = dedupeIssues(stage.issues ?? []);
  if (structured.length > 0) {
    return structured;
  }
  return dedupeIssues(
    extractTextIssues(
      normalizeStage(stage.stage),
      stage.stderr,
      stage.stdout,
      stage.exitCode,
    ),
  );
}

export function deriveExecuteIssues(execution: ExecuteResult) {
  if (execution.success) {
    return [];
  }
  const structured = dedupeIssues(execution.issues ?? []);
  if (structured.length > 0) {
    return structured;
  }
  return dedupeIssues(extractTextIssues("run", execution.stderr, execution.stdout, execution.exitCode));
}

function parseCheckJsonIssues(result: CheckResult) {
  let payload: { diagnostics?: CheckJsonDiagnostic[] };
  try {
    payload = JSON.parse(result.stdout) as { diagnostics?: CheckJsonDiagnostic[] };
  } catch {
    return [];
  }

  if (!Array.isArray(payload.diagnostics)) {
    return [];
  }

  const parsed = payload.diagnostics
      .map((diagnostic): TaskIssue | null => {
        const normalized = normalizeCompilerDiagnosticForTs(diagnostic, result.targetPath);
        const message = normalized.message;
        if (!message) {
          return null;
        }
        const suggestion = Array.isArray(diagnostic.structured_hints)
          ? diagnostic.structured_hints.find((hint) => typeof hint.title === "string")?.title
          : null;
        const logLine = findJsonDiagnosticLine(result.stdout, message);

        return {
          kind: "compiler_diagnostic" as const,
          severity: normalized.severity.task as TaskIssue["severity"],
          stage: "check" as const,
          summary: firstMeaningfulLine(message),
          detail: message,
          diagnosticCode: normalized.code,
          diagnosticDomain: normalized.domain,
          diagnosticCategory: normalized.category,
          diagnosticSchema: normalized.schema,
          notes: normalized.notes,
          expected: normalized.expected,
          fixits: normalized.fixits,
          filePath: normalized.filePath,
          line: normalized.line,
          column: normalized.column,
          exitCode: result.exitCode ?? null,
          outputChannel: "check",
          streamChannel: "stdout",
          logLineStart: logLine,
          logLineEnd: logLine,
          rawSnippet: JSON.stringify(diagnostic),
          suggestion: typeof suggestion === "string" ? suggestion : null,
        };
      })
      .filter((issue): issue is TaskIssue => issue !== null);

  return dedupeIssues(parsed);
}

function extractTextIssues(
  stage: TaskIssueStage,
  stderr: string,
  stdout: string,
  exitCode?: number | null,
) {
  const primaryStream = stderr.trim() ? "stderr" : "stdout";
  const primary = primaryStream === "stderr" ? stderr : stdout;
  if (!primary.trim()) {
    return [];
  }

  const issues: TaskIssue[] = [];
  const errorBlock = collectErrorBlock(primary);
  if (errorBlock) {
    issues.push(
      createIssue({
        kind: inferKind(stage, errorBlock.text),
        stage,
        summary: stripErrorPrefix(firstMeaningfulLine(errorBlock.text)),
        detail: errorBlock.text,
        exitCode,
        rawSnippet: errorBlock.text,
        location: findLocation(primary),
        outputChannel: outputChannelForStage(stage),
        streamChannel: primaryStream,
        logLineStart: errorBlock.start,
        logLineEnd: errorBlock.end,
        suggestion: inferSuggestion(stage, primary),
      }),
    );
  }

  for (const needle of [
    "manifest path",
    "no bin target named",
    "undefined symbol",
    "library 'System' not found",
    "linker command failed",
    "panicked at",
    "LLVM ERROR",
  ]) {
    const line = firstLineContaining(primary, needle);
    if (!line) {
      continue;
    }
    const snippet = captureSnippet(primary, line.index);
    issues.push(
      createIssue({
        kind: inferKind(stage, line.text),
        stage,
        summary: line.text,
        detail: snippet.text,
        exitCode,
        rawSnippet: snippet.text,
        location: findLocation(primary),
        outputChannel: outputChannelForStage(stage),
        streamChannel: primaryStream,
        logLineStart: snippet.start,
        logLineEnd: snippet.end,
        suggestion: inferSuggestion(stage, primary),
      }),
    );
  }

  if (issues.length === 0) {
    const summary = fallbackErrorSummary(primary);
    issues.push(
      createIssue({
        kind: inferKind(stage, primary),
        stage,
        summary,
        detail: primary.trim(),
        exitCode,
        rawSnippet: primary.trim(),
        location: findLocation(primary),
        outputChannel: outputChannelForStage(stage),
        streamChannel: primaryStream,
        logLineStart: 1,
        logLineEnd: primary.split("\n").length,
        suggestion: inferSuggestion(stage, primary),
      }),
    );
  }

  return dedupeIssues(issues);
}

function createIssue({
  kind,
  stage,
  summary,
  detail,
  exitCode,
  rawSnippet,
  location,
  outputChannel,
  streamChannel,
  logLineStart,
  logLineEnd,
  suggestion,
}: {
  kind: TaskIssueKind;
  stage: TaskIssueStage;
  summary: string;
  detail: string;
  exitCode?: number | null;
  rawSnippet?: string | null;
  location: ReturnType<typeof findLocation>;
  outputChannel?: TaskIssue["outputChannel"];
  streamChannel?: TaskIssue["streamChannel"];
  logLineStart?: number | null;
  logLineEnd?: number | null;
  suggestion?: string | null;
}) {
  return {
    kind,
    severity: "error",
    stage,
    summary: summary.trim() || fallbackErrorSummary(detail),
    detail,
    filePath: location.filePath,
    line: location.line,
    column: location.column,
    exitCode: exitCode ?? null,
    outputChannel: outputChannel ?? null,
    streamChannel: streamChannel ?? null,
    logLineStart: logLineStart ?? null,
    logLineEnd: logLineEnd ?? null,
    rawSnippet: rawSnippet ?? null,
    suggestion: suggestion ?? null,
  } satisfies TaskIssue;
}

function inferKind(stage: TaskIssueStage, text: string): TaskIssueKind {
  if (
    text.includes("undefined symbol") ||
    text.includes("linker command failed") ||
    text.includes("library 'System' not found")
  ) {
    return "linker_error";
  }
  if (text.includes("panicked at")) {
    return "panic";
  }
  if (stage === "run") {
    return "runtime_error";
  }
  return "tool_error";
}

function inferSuggestion(stage: TaskIssueStage, text: string) {
  if (text.includes("manifest path") && text.includes("does not exist")) {
    return "manifest-path と作業ディレクトリの解決結果を確認してください。";
  }
  if (text.includes("no bin target named")) {
    return "Cargo.toml の bin 名と `--bin` 引数を一致させてください。";
  }
  if (text.includes("undefined symbol")) {
    return "リンク対象ライブラリと必要シンボルが揃っているか確認してください。";
  }
  if (text.includes("library 'System' not found")) {
    return "macOS SDK と linker 設定を確認してください。";
  }
  if (stage === "run" && text.includes("No such file or directory")) {
    return "実行ファイルの生成パスと build 成功状態を確認してください。";
  }
  return null;
}

function dedupeIssues(issues: TaskIssue[]) {
  return issues.filter((issue, index) => {
    return (
      issues.findIndex((candidate) => {
        return (
          candidate.kind === issue.kind &&
          candidate.stage === issue.stage &&
          candidate.summary === issue.summary &&
          candidate.filePath === issue.filePath &&
          candidate.line === issue.line &&
          candidate.column === issue.column
        );
      }) === index
    );
  });
}

function normalizeSeverity(value: unknown): TaskIssue["severity"] {
  return normalizeDiagnosticSeverity(value).task as TaskIssue["severity"];
}

function normalizeCompilerDiagnosticForTs(diagnostic: CheckJsonDiagnostic, fallbackPath: string) {
  return (
    normalizeCompilerDiagnosticPayload as (
      diagnostic: unknown,
      fallbackPath?: string | null,
    ) => {
      code: string | null;
      domain: string | null;
      category: string | null;
      severity: { task: string };
      schema: string;
      message: string;
      filePath: string | null;
      line: number | null;
      column: number | null;
      notes: string[];
      expected: string[];
      fixits: unknown[];
    }
  )(diagnostic, fallbackPath);
}

function normalizeStage(stage: string): TaskIssueStage {
  switch (stage) {
    case "frontend":
    case "backend":
    case "llc":
    case "clang":
    case "run":
    case "system":
      return stage;
    case "check":
    default:
      return "check";
  }
}

function toNumberOrNull(value: unknown) {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function firstMeaningfulLine(text: string) {
  return (
    text
      .split("\n")
      .map((line) => line.trim())
      .find((line) => line.length > 0) ?? text.trim()
  );
}

function stripErrorPrefix(line: string) {
  return line.replace(/^error:\s*/i, "").trim() || line.trim();
}

function firstLineContaining(text: string, needle: string) {
  const lines = text.split("\n");
  const index = lines.findIndex((line) => line.includes(needle));
  if (index < 0) {
    return null;
  }
  return {
    text: lines[index].trim(),
    index,
  };
}

function collectErrorBlock(text: string) {
  const lines = text.split("\n");
  const startIndex = lines.findIndex((line) => line.trim().startsWith("error:"));
  if (startIndex < 0) {
    return null;
  }
  const collected: string[] = [];
  for (let index = startIndex; index < lines.length; index += 1) {
    const trimmed = lines[index].trim();
    if (
      index > startIndex &&
      trimmed &&
      !trimmed.startsWith("-->") &&
      !trimmed.startsWith("Caused by:") &&
      !trimmed.startsWith("=") &&
      !trimmed.startsWith("note:") &&
      !trimmed.startsWith("help:") &&
      !trimmed.startsWith(">>>")
    ) {
      break;
    }
    collected.push(trimmed);
  }
  const block = collected.join("\n").trim();
  return block
    ? {
        text: block,
        start: startIndex + 1,
        end: startIndex + collected.length,
      }
    : null;
}

function captureSnippet(text: string, startIndex: number) {
  const lines = text.split("\n");
  const snippet = lines.slice(startIndex, startIndex + 4).join("\n").trim();
  return {
    text: snippet,
    start: startIndex + 1,
    end: Math.min(lines.length, startIndex + 4),
  };
}

function fallbackErrorSummary(text: string) {
  const candidate = text
    .split("\n")
    .map((line) => line.trim())
    .find((line) => {
      const lower = line.toLowerCase();
      return lower.includes("error") || lower.includes("failed") || lower.includes("panic");
    });
  return candidate || firstMeaningfulLine(text);
}

function findLocation(text: string) {
  for (const line of text.split("\n")) {
    const trimmed = line.trim();
    const cargoMatch = trimmed.match(/^-->\s+(.+?):(\d+):(\d+)$/);
    if (cargoMatch) {
      return {
        filePath: cargoMatch[1],
        line: Number(cargoMatch[2]),
        column: Number(cargoMatch[3]),
      };
    }
    const genericMatch = trimmed.match(/^(.+?):(\d+):(\d+)(?::|\s|$)/);
    if (genericMatch) {
      return {
        filePath: genericMatch[1],
        line: Number(genericMatch[2]),
        column: Number(genericMatch[3]),
      };
    }
  }
  return {
    filePath: null,
    line: null,
    column: null,
  };
}

function outputChannelForStage(stage: TaskIssueStage): TaskIssue["outputChannel"] {
  switch (stage) {
    case "check":
      return "check";
    case "run":
      return "run";
    case "system":
      return "system";
    default:
      return "build";
  }
}

function findJsonDiagnosticLine(stdout: string, message: string) {
  const index = stdout.split("\n").findIndex((line) => line.includes(message));
  return index >= 0 ? index + 1 : null;
}
