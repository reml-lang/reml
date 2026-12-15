import type { ProblemEntry } from "@/types";
import { useMemo, useState } from "react";

type ProblemsPanelProps = {
  diagnosticsStatus: string;
  problems: ProblemEntry[];
  activePath: string | null;
  labels: ProblemsPanelLabels;
  onSelectProblem: (problem: ProblemEntry) => void | Promise<void>;
  onQuickFix: (problem: ProblemEntry) => void | Promise<void>;
  onRevealOutput: (problem: ProblemEntry) => void | Promise<void>;
};

export type ProblemsPanelLabels = {
  title: string;
  scopeLabel: string;
  workspaceScope: string;
  activeScope: string;
  workspaceScopeTitle: string;
  activeScopeTitle: string;
  severityFilter: string;
  sourceFilter: string;
  noLocation: string;
  quickFix: string;
  output: string;
  outputWithLog: string;
  outputWithoutLog: string;
  runId: string;
  emptyTitle: string;
  emptyDescription: string;
  hintPrefix: string;
  expectedPrefix: string;
  notesPrefix: string;
  updatedAt: (value: string) => string;
  severityFilterOptions: Record<"all" | "error" | "warning" | "info", string>;
  sourceFilterOptions: Record<ProblemEntry["source"] | "all", string>;
  freshness: Record<ProblemEntry["freshness"], string>;
};

export function ProblemsPanel({
  diagnosticsStatus,
  problems,
  activePath,
  labels,
  onSelectProblem,
  onQuickFix,
  onRevealOutput,
}: ProblemsPanelProps) {
  const [viewMode, setViewMode] = useState<"workspace" | "active">("workspace");
  const [severityFilter, setSeverityFilter] = useState<"all" | "error" | "warning" | "info">("all");
  const [sourceFilter, setSourceFilter] = useState<ProblemEntry["source"] | "all">("all");
  const errorCount = problems.filter((problem) => problem.severity === 1).length;
  const warningCount = problems.filter((problem) => problem.severity === 2).length;
  const infoCount = problems.filter((problem) => problem.severity === 3).length;
  const hintCount = problems.filter((problem) => problem.severity === 4).length;
  const filteredProblems = useMemo(
    () =>
      problems.filter((problem) => {
        if (viewMode === "active" && (!activePath || problem.path !== activePath)) {
          return false;
        }
        if (sourceFilter !== "all" && problem.source !== sourceFilter) {
          return false;
        }
        if (severityFilter === "error") {
          return problem.severity === 1;
        }
        if (severityFilter === "warning") {
          return problem.severity === 2;
        }
        if (severityFilter === "info") {
          return problem.severity === 3 || problem.severity === 4 || problem.severity == null;
        }
        return true;
      }),
    [activePath, problems, severityFilter, sourceFilter, viewMode],
  );
  const groupedProblems = useMemo(() => groupProblemsByFile(filteredProblems), [filteredProblems]);

  return (
    <div className="bottom-content problems-panel">
      <div className="bottom-content__header problems-panel__header">
        <div className="problems-panel__scope">
          <h2 className="sr-only">{labels.title}</h2>
          <div className="problems-panel__segmented" aria-label={labels.scopeLabel}>
            {(["workspace", "active"] as const).map((value) => (
              <button
                key={value}
                type="button"
                aria-label={value === "workspace" ? labels.workspaceScopeTitle : labels.activeScopeTitle}
                className={
                  viewMode === value
                    ? "problems-panel__segment problems-panel__segment--active"
                    : "problems-panel__segment"
                }
                onClick={() => setViewMode(value)}
              >
                {value === "workspace" ? labels.workspaceScope : labels.activeScope}
              </button>
            ))}
          </div>
          <span className="problems-panel__status" title={diagnosticsStatus}>
            {diagnosticsStatus}
          </span>
        </div>
        <div className="panel-metrics problems-panel__toolbar">
          <span className="metric-pill metric-pill--error">E {errorCount}</span>
          <span className="metric-pill metric-pill--warning">W {warningCount}</span>
          <span className="metric-pill">I {infoCount}</span>
          <span className="metric-pill">H {hintCount}</span>
          <label>
            <span className="sr-only">{labels.severityFilter}</span>
            <select
              value={severityFilter}
              onChange={(event) =>
                setSeverityFilter(event.currentTarget.value as typeof severityFilter)
              }
            >
              {(["all", "error", "warning", "info"] as const).map((value) => (
                <option key={value} value={value}>
                  {labels.severityFilterOptions[value]}
                </option>
              ))}
            </select>
          </label>
          <label>
            <span className="sr-only">{labels.sourceFilter}</span>
            <select
              value={sourceFilter}
              onChange={(event) =>
                setSourceFilter(event.currentTarget.value as typeof sourceFilter)
              }
            >
              {(["all", "lsp", "check", "build", "run", "index"] as const).map((value) => (
                <option key={value} value={value}>
                  {labels.sourceFilterOptions[value]}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
      <div className="bottom-content__body">
        {filteredProblems.length > 0 ? (
          <div className="problems-list">
            {groupedProblems.map((group) => (
              <section key={group.path} className="problem-file-group">
                <div className="problem-file-group__header">
                  <strong>{group.path || labels.noLocation}</strong>
                  <span>{group.problems.length}</span>
                </div>
                <ul>
                  {group.problems.map((problem) => (
                    <li key={problem.key}>
                      <button
                        type="button"
                        className="problem-item"
                        onClick={() => void onSelectProblem(problem)}
                        title={[
                          problem.message,
                          problem.suggestion ? `${labels.hintPrefix}: ${problem.suggestion}` : null,
                          problem.expected?.length ? `${labels.expectedPrefix}: ${problem.expected.join(", ")}` : null,
                          problem.notes?.length ? `${labels.notesPrefix}: ${problem.notes.join(" / ")}` : null,
                        ].filter(Boolean).join("\n")}
                      >
                        <span className="problem-item__headline">
                          <strong className={`problem-item__severity problem-item__severity--${severityTone(problem.severity)}`}>
                            {severityLabel(problem.severity)}
                          </strong>
                          <span className="problem-item__message">{problem.message}</span>
                          <span className="problem-item__location">
                            {problem.range.start.line + 1}:{problem.range.start.character + 1}
                          </span>
                        </span>
                        <span className="problem-item__meta">
                          <span className={`problem-badge problem-badge--${problem.source}`}>
                            {problem.sourceLabel}
                          </span>
                          {problem.freshness !== "fresh" ? (
                            <span className={`problem-badge problem-badge--${problem.freshness}`}>
                              {labels.freshness[problem.freshness]}
                            </span>
                          ) : null}
                          {problem.taskStage ? <span>{problem.taskStage}</span> : null}
                          {problem.runId ? (
                            <span className="problem-badge problem-badge--run-id">
                              {labels.runId} #{shortRunId(problem.runId)}
                            </span>
                          ) : null}
                          {problem.updatedAt ? <span>{labels.updatedAt(problem.updatedAt)}</span> : null}
                          {problem.outputChannel ? (
                            <span
                              className={
                                problem.logLineStart
                                  ? "problem-badge problem-badge--log"
                                  : "problem-badge problem-badge--log-missing"
                              }
                            >
                              {problem.logLineStart ? labels.outputWithLog : labels.outputWithoutLog}
                            </span>
                          ) : null}
                          {problem.diagnosticCategory ? <span>{problem.diagnosticCategory}</span> : null}
                          {(problem.diagnosticCode ?? problem.kind) ? (
                            <span>{problem.diagnosticCode ?? problem.kind}</span>
                          ) : null}
                        </span>
                      </button>
                      <div className="problem-item__actions">
                        {canQuickFix(problem) ? (
                          <button
                            type="button"
                            className="problem-item__quickfix"
                            onClick={() => void onQuickFix(problem)}
                          >
                            {labels.quickFix}
                          </button>
                        ) : null}
                        {problem.outputChannel ? (
                          <button
                            type="button"
                            className="problem-item__quickfix"
                            onClick={() => void onRevealOutput(problem)}
                          >
                            {labels.output}
                          </button>
                        ) : null}
                      </div>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        ) : (
          <div className="empty-panel-state">
            <strong>{labels.emptyTitle}</strong>
            <p>{labels.emptyDescription}</p>
          </div>
        )}
      </div>
    </div>
  );
}

function shortRunId(runId: string) {
  const parts = runId.split("-");
  return parts.length >= 2 ? parts.slice(-2).join("-") : runId;
}

function groupProblemsByFile(problems: ProblemEntry[]) {
  const groups = new Map<string, ProblemEntry[]>();
  for (const problem of problems) {
    const key = problem.path || "";
    groups.set(key, [...(groups.get(key) ?? []), problem]);
  }
  return [...groups.entries()].map(([path, groupProblems]) => ({
    path,
    problems: groupProblems,
  }));
}

function canQuickFix(problem: ProblemEntry) {
  return problem.source === "lsp" || problem.kind === "import.alias_conflict";
}

function severityLabel(severity?: number | null) {
  switch (severity) {
    case 1:
      return "E";
    case 2:
      return "W";
    case 3:
      return "I";
    case 4:
      return "H";
    default:
      return "I";
  }
}

function severityTone(severity?: number | null) {
  switch (severity) {
    case 1:
      return "error";
    case 2:
      return "warning";
    case 3:
      return "info";
    case 4:
      return "hint";
    default:
      return "info";
  }
}
