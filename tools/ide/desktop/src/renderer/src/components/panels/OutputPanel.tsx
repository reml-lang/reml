import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { ChevronRight } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type {
  BuildRunResult,
  BuildStageResult,
  CheckResult,
  ExecuteResult,
  TaskIssue,
} from "../../types";
import type { ResourceUsageSummary } from "../../../../shared/resourceMonitorModel";
import type {
  ChannelState,
  OutputChannel,
  TaskResultHistoryEntry,
  TaskState,
} from "../../stores/executionStore";
import {
  deriveBuildIssues,
  deriveCheckIssues,
  deriveExecuteIssues,
  deriveRunIssues,
  deriveStageIssues,
} from "../../lib/taskIssues";

type OutputPanelProps = {
  activeChannel: OutputChannel;
  channelState: ChannelState;
  outputText: string;
  testRunOutput: string | null;
  labels: OutputPanelLabels;
  revealedProblem?: {
    path: string;
    line: number;
    column: number;
    sourceLabel: string;
    freshness: "fresh" | "stale" | "running" | "cleared";
    updatedAt?: string | null;
    stage?: string | null;
    message: string;
    kind?: string | null;
    streamChannel?: string | null;
    runId?: string | null;
    logLineStart?: number | null;
    logLineEnd?: number | null;
  } | null;
  checkResult: CheckResult | null;
  checkProblemsCount: number;
  buildResult: BuildRunResult | null;
  taskState: TaskState;
  resultHistory: TaskResultHistoryEntry[];
  onSelectChannel: (channel: OutputChannel) => void;
  onRevealLocation?: (path: string, line: number, column: number) => void | Promise<void>;
};

export type OutputPanelLabels = {
  title: string;
  channelAria: string;
  channels: Record<OutputChannel, string>;
  channelDescriptions: Record<OutputChannel, string>;
  phases: Record<TaskState["phase"], string>;
  status: {
    checkOk: string;
    checkFailed: string;
    buildOk: string;
    buildFailed: string;
    runOk: string;
    runFailed: string;
    buildRunOk: string;
    buildRunFailed: string;
  };
  summary: {
    noCheckResult: string;
    checkRunning: string;
    checkOk: string;
    checkFailed: string;
    noBuildResult: string;
    buildRunning: string;
    buildOk: string;
    buildFailed: string;
    noRunResult: string;
    runStarting: string;
    runOk: string;
    runFailed: string;
    diagnostics: (count: number) => string;
    issues: (count: number) => string;
    stages: (count: number) => string;
    lineCount: (count: number) => string;
    sections: (count: number) => string;
    updatedAt: (value: string | null) => string;
  };
  revealed: {
    title: string;
    logFallback: string;
    noLocation: string;
    logUnavailable: string;
    freshness: Record<"fresh" | "stale" | "running" | "cleared", string>;
  };
  logs: {
    rawLogs: string;
    stageLogs: string;
    executionLogs: string;
    systemLog: string;
    empty: string;
    noExecutionResult: string;
    open: string;
    closed: string;
  };
  issues: {
    title: string;
    emptyCheck: string;
    emptyBuild: string;
    emptyRun: string;
    hintPrefix: string;
  };
  empty: {
    checkTitle: string;
    checkRunning: string;
    checkDescription: string;
    buildTitle: string;
    buildRunning: string;
    buildDescription: string;
    runTitle: string;
    runRunning: string;
    runDescription: string;
  };
  system: {
    title: string;
    description: string;
  };
  facts: {
    task: string;
    target: string;
    started: string;
    finished: string;
    duration: string;
    none: string;
  };
  history: {
    title: string;
    empty: string;
    run: string;
    target: string;
    finished: string;
    duration: string;
  };
  words: {
    ok: string;
    failed: string;
    available: string;
    none: string;
    exit: string;
    stage: string;
    stream: string;
    execution: string;
    stderr: string;
    resource: string;
  };
};

export function OutputPanel({
  activeChannel,
  channelState,
  outputText,
  testRunOutput,
  labels,
  revealedProblem,
  checkResult,
  checkProblemsCount,
  buildResult,
  taskState,
  resultHistory,
  onSelectChannel,
  onRevealLocation,
}: OutputPanelProps) {
  const showTestOutput = activeChannel === "run" && testRunOutput !== null;
  const failureSummary = showTestOutput ? null : deriveFailureSummary(activeChannel, checkResult, buildResult, labels);
  const compactSummary = compactOutputSummary(
    activeChannel,
    checkResult,
    checkProblemsCount,
    buildResult,
    taskState,
    outputText,
    labels,
  );

  return (
    <div className="bottom-content output-panel">
      <div className="bottom-content__header output-panel__header">
        <div className="output-panel__status">
          <h2 className="sr-only">{labels.title}</h2>
          <div className="output-panel__segmented" aria-label={labels.channelAria}>
            {OUTPUT_CHANNELS.map((channel) => (
              <button
                key={channel}
                type="button"
                className={`output-panel__segment${
                  activeChannel === channel ? " output-panel__segment--active" : ""
                }`}
                aria-pressed={activeChannel === channel}
                onClick={() => onSelectChannel(channel)}
              >
                {labels.channels[channel]}
              </button>
            ))}
          </div>
          <span className="output-panel__channel">{labels.channelDescriptions[activeChannel]}</span>
          <span className={`output-panel__phase output-panel__phase--${taskState.phase}`}>
            {labels.phases[taskState.phase]}
          </span>
          <span className="output-panel__summary" title={compactSummary}>
            {compactSummary}
          </span>
        </div>
        <div className="panel-metrics output-panel__metrics">
          <span className="metric-pill">{lineCountLabel(outputText, labels)}</span>
          <span className="metric-pill">{labels.summary.updatedAt(channelState.updatedAt)}</span>
          {activeChannel === "check" && checkResult ? (
            <span
              className={`metric-pill${checkResult.success ? " metric-pill--success" : " metric-pill--error"}`}
            >
              {checkResult.success ? labels.status.checkOk : labels.status.checkFailed}
            </span>
          ) : null}
          {!showTestOutput && (activeChannel === "build" || activeChannel === "run") && buildResult ? (
            <span
              className={`metric-pill${buildResult.success ? " metric-pill--success" : " metric-pill--error"}`}
            >
              {buildResult.success ? labels.status.buildOk : labels.status.buildFailed}
            </span>
          ) : null}
        </div>
      </div>
      <div className="bottom-content__body bottom-content__body--output">
        <div className="output-summary">
          {revealedProblem ? (
            <RevealedProblemCard problem={revealedProblem} labels={labels} />
          ) : null}
          {failureSummary ? (
            <FailureSummaryCard summary={failureSummary} />
          ) : null}
          {activeChannel === "check" && (!failureSummary || !checkResult) ? (
            <CheckSummary result={checkResult} problemsCount={checkProblemsCount} taskState={taskState} labels={labels} />
          ) : null}
          {activeChannel === "build" ? (
            <BuildSummary result={buildResult} taskState={taskState} compact={Boolean(failureSummary)} labels={labels} />
          ) : null}
          {activeChannel === "run" && !showTestOutput && (!failureSummary || !buildResult?.execution) ? (
            <RunSummary result={buildResult} taskState={taskState} labels={labels} />
          ) : null}
          {activeChannel === "system" ? (
            <SystemSummary text={outputText} taskState={taskState} labels={labels} />
          ) : null}
        </div>
        <div className="output-panel__logs">
          {showTestOutput ? (
            <section className="raw-log-card" aria-label="テスト結果" aria-live="polite">
              <pre className="test-result-output">{testRunOutput}</pre>
            </section>
          ) : renderRawSections(activeChannel, outputText, checkResult, buildResult, labels, revealedProblem)}
        </div>
        {activeChannel === "check" ? (
          <IssueList
            title={labels.issues.title}
            issues={deriveCheckIssues(checkResult)}
            emptyLabel={labels.issues.emptyCheck}
            labels={labels}
            onRevealLocation={onRevealLocation}
          />
        ) : null}
        {activeChannel === "build" ? (
          <IssueList
            title={labels.issues.title}
            issues={deriveBuildIssues(buildResult)}
            emptyLabel={labels.issues.emptyBuild}
            labels={labels}
            onRevealLocation={onRevealLocation}
          />
        ) : null}
        {activeChannel === "run" && !showTestOutput ? (
          <IssueList
            title={labels.issues.title}
            issues={deriveRunIssues(buildResult)}
            emptyLabel={labels.issues.emptyRun}
            labels={labels}
            onRevealLocation={onRevealLocation}
          />
        ) : null}
        <TaskResultHistory entries={resultHistory} labels={labels} />
      </div>
    </div>
  );
}

const OUTPUT_CHANNELS: OutputChannel[] = ["system", "check", "build", "run"];

function RevealedProblemCard({
  problem,
  labels,
}: {
  problem: {
    path: string;
    line: number;
    column: number;
    sourceLabel: string;
    freshness: "fresh" | "stale" | "running" | "cleared";
    updatedAt?: string | null;
    stage?: string | null;
    message: string;
    kind?: string | null;
    streamChannel?: string | null;
    runId?: string | null;
    logLineStart?: number | null;
    logLineEnd?: number | null;
  };
  labels: OutputPanelLabels;
}) {
  const logRange = formatLogRange(problem);
  return (
    <div className="failure-summary-card failure-summary-card--revealed">
      <div className="output-summary__headline">
        <strong>{labels.revealed.title}</strong>
        <span>{logRange ?? labels.revealed.logFallback}</span>
      </div>
      <div className="output-summary__meta">
        <span>{problem.sourceLabel}</span>
        <span>{labels.revealed.freshness[problem.freshness]}</span>
        {problem.stage ? <span>{labels.words.stage}={problem.stage}</span> : null}
        {problem.runId ? <span>{labels.history.run} #{shortRunId(problem.runId)}</span> : null}
        {problem.streamChannel ? <span>{labels.words.stream}={problem.streamChannel}</span> : null}
        {problem.kind ? <span>{problem.kind}</span> : null}
        {problem.updatedAt ? <span>{labels.summary.updatedAt(problem.updatedAt)}</span> : null}
      </div>
      <div className="output-summary__meta">
        <span>{problem.path || labels.revealed.noLocation}</span>
        <span>
          {problem.line}:{problem.column}
        </span>
        {logRange ? <span>{logRange}</span> : <span>{labels.revealed.logUnavailable}</span>}
      </div>
      <p className="failure-summary-card__message">{problem.message}</p>
    </div>
  );
}

function formatLogRange(problem: {
  logLineStart?: number | null;
  logLineEnd?: number | null;
  streamChannel?: string | null;
}) {
  if (!problem.logLineStart) {
    return null;
  }
  const end = problem.logLineEnd && problem.logLineEnd !== problem.logLineStart
    ? `-${problem.logLineEnd}`
    : "";
  const stream = problem.streamChannel ? `${problem.streamChannel}:` : "";
  return `${stream}log ${problem.logLineStart}${end}`;
}

function renderRawSections(
  activeChannel: OutputChannel,
  outputText: string,
  checkResult: CheckResult | null,
  buildResult: BuildRunResult | null,
  labels: OutputPanelLabels,
  revealedProblem?: {
    path: string;
    line: number;
    column: number;
    stage?: string | null;
    message: string;
    streamChannel?: string | null;
    logLineStart?: number | null;
    logLineEnd?: number | null;
  } | null,
) {
  const highlight = revealedProblem ? buildLogHighlight(revealedProblem) : null;
  switch (activeChannel) {
    case "check":
      return (
        <RawLogSections
          title={labels.logs.rawLogs}
          sections={[
            { id: "check-stdout", title: "stdout", tone: "neutral", content: checkResult?.stdout || labels.logs.empty },
            { id: "check-stderr", title: "stderr", tone: "error", content: checkResult?.stderr || labels.logs.empty },
          ]}
          labels={labels}
          highlight={highlight}
        />
      );
    case "build":
      return (
        <RawLogSections
          title={labels.logs.stageLogs}
          sections={(buildResult?.stages ?? []).flatMap((stage) => {
            const stageContext = { stage: stage.stage };
            return [
              {
                id: `stage-${stage.stage}-meta`,
                title: `${stage.stage} ${stage.success ? labels.words.ok : labels.words.failed}`,
                tone: stage.success ? "neutral" as const : "error" as const,
                content: formatStageMetadataSection(stage),
                defaultOpen: !stage.success,
                context: stageContext,
              },
              {
                id: `stage-${stage.stage}-stdout`,
                title: `${stage.stage} stdout`,
                tone: stage.stdout.trim() ? "success" as const : "neutral" as const,
                content: stage.stdout || labels.logs.empty,
                defaultOpen: highlightMatches(stage.stdout, highlight, {
                  ...stageContext,
                  streamChannel: "stdout",
                }),
                context: { ...stageContext, streamChannel: "stdout" },
              },
              {
                id: `stage-${stage.stage}-stderr`,
                title: `${stage.stage} stderr`,
                tone: stage.stderr.trim() ? "error" as const : "neutral" as const,
                content: stage.stderr || labels.logs.empty,
                defaultOpen:
                  !stage.success ||
                  highlightMatches(stage.stderr, highlight, {
                    ...stageContext,
                    streamChannel: "stderr",
                  }),
                context: { ...stageContext, streamChannel: "stderr" },
              },
            ];
          })}
          labels={labels}
          highlight={highlight}
        />
      );
    case "run":
      return buildResult?.execution ? (
        <RawLogSections
          title={labels.logs.executionLogs}
          sections={[
            {
              id: "run-stdout",
              title: "stdout",
              tone: buildResult.execution.stdout.trim() ? "success" : "neutral",
              content: buildResult.execution.stdout || labels.logs.empty,
              defaultOpen:
                buildResult.execution.stdout.trim().length > 0 ||
                highlightMatches(buildResult.execution.stdout, highlight, {
                  stage: "run",
                  streamChannel: "stdout",
                }),
              autoOpenWhenContent: true,
              context: { stage: "run", streamChannel: "stdout" },
              terminalSize: "short",
            },
            {
              id: "run-stderr",
              title: "stderr",
              tone: buildResult.execution.stderr.trim() ? "error" : "neutral",
              content: buildResult.execution.stderr || labels.logs.empty,
              defaultOpen:
                buildResult.execution.stderr.trim().length > 0 ||
                highlightMatches(buildResult.execution.stderr, highlight, {
                  stage: "run",
                  streamChannel: "stderr",
                }),
              autoOpenWhenContent: true,
              context: { stage: "run", streamChannel: "stderr" },
            },
          ]}
          labels={labels}
          highlight={highlight}
        />
      ) : (
        <RawLogSections
          title={labels.logs.executionLogs}
          sections={[{ id: "run-empty", title: "run", tone: "neutral", content: labels.logs.noExecutionResult }]}
          labels={labels}
          highlight={highlight}
        />
      );
    case "system":
    default:
      return (
        <RawLogSections
          title={labels.logs.systemLog}
          sections={[{ id: "system-log", title: "system", tone: "neutral", content: outputText || labels.logs.empty, defaultOpen: true }]}
          labels={labels}
          highlight={highlight}
        />
      );
  }
}

function compactOutputSummary(
  channel: OutputChannel,
  checkResult: CheckResult | null,
  checkProblemsCount: number,
  buildResult: BuildRunResult | null,
  taskState: TaskState,
  outputText: string,
  labels: OutputPanelLabels,
) {
  switch (channel) {
    case "check":
      if (!checkResult) {
        return taskState.phase === "running" ? labels.summary.checkRunning : labels.summary.noCheckResult;
      }
      return [
        checkResult.success ? labels.summary.checkOk : labels.summary.checkFailed,
        `${labels.words.exit} ${String(checkResult.exitCode)}`,
        labels.summary.diagnostics(checkProblemsCount),
        labels.summary.issues(deriveCheckIssues(checkResult).length),
        `${checkResult.durationMs}ms`,
      ].join(" / ");
    case "build":
      if (!buildResult) {
        return taskState.phase === "running" ? labels.summary.buildRunning : labels.summary.noBuildResult;
      }
      return [
        buildResult.success ? labels.summary.buildOk : labels.summary.buildFailed,
        labels.summary.stages(buildResult.stages.length),
        labels.summary.issues(deriveBuildIssues(buildResult).length),
        `${buildResult.durationMs}ms`,
      ].join(" / ");
    case "run":
      if (!buildResult?.execution) {
        return taskState.phase === "running" ? labels.summary.runStarting : labels.summary.noRunResult;
      }
      return [
        buildResult.execution.success ? labels.summary.runOk : labels.summary.runFailed,
        `${labels.words.exit} ${String(buildResult.execution.exitCode)}`,
        labels.summary.issues(deriveRunIssues(buildResult).length),
        `${buildResult.execution.durationMs}ms`,
      ].join(" / ");
    case "system":
    default:
      return outputText.trim()
        ? `${lineCountLabel(outputText, labels)} / ${taskState.summary}`
        : taskState.summary;
  }
}

function FailureSummaryCard({
  summary,
}: {
  summary: {
    title: string;
    stage: string;
    summary: string;
    path: string;
    exitCode: string;
    durationMs: string;
  };
}) {
  return (
    <div className="failure-summary-card">
      <div className="output-summary__headline">
        <strong>{summary.title}</strong>
        <span>{summary.durationMs}</span>
      </div>
      <div className="output-summary__meta">
        <span>{summary.stage}</span>
        <span>{summary.exitCode}</span>
        <span>{summary.path}</span>
      </div>
      <p className="failure-summary-card__message">{summary.summary}</p>
    </div>
  );
}

function IssueList({
  title,
  issues,
  emptyLabel,
  labels,
  onRevealLocation,
}: {
  title: string;
  issues: TaskIssue[];
  emptyLabel: string;
  labels: OutputPanelLabels;
  onRevealLocation?: (path: string, line: number, column: number) => void | Promise<void>;
}) {
  if (issues.length === 0) {
    return (
      <div className="empty-panel-state empty-panel-state--compact">
        <strong>{title}</strong>
        <p>{emptyLabel}</p>
      </div>
    );
  }

  return (
    <section className="issue-list-card">
      <div className="output-summary__headline">
        <strong>{title}</strong>
        <span>{labels.summary.issues(issues.length)}</span>
      </div>
      <div className="issue-list">
        {issues.map((issue, index) => {
          const canReveal =
            Boolean(issue.filePath) &&
            typeof issue.line === "number" &&
            typeof issue.column === "number" &&
            onRevealLocation;
          if (canReveal) {
            return (
              <button
                key={`${issue.stage}-${issue.summary}-${index}`}
                type="button"
                className={`issue-item issue-item--${issue.severity} issue-item--clickable`}
                title={issueDetailTitle(issue, labels)}
                onClick={() =>
                  void onRevealLocation?.(
                    issue.filePath!,
                    issue.line!,
                    issue.column!,
                  )
                }
              >
                <div className="issue-item__headline">
                  <span className={`issue-item__severity issue-item__severity--${issue.severity}`}>
                    {issue.severity === "error" ? "E" : issue.severity === "warning" ? "W" : "I"}
                  </span>
                  <strong>{issue.summary}</strong>
                </div>
                <div className="issue-item__meta">
                  <span>{issue.stage}</span>
                  <span>{issue.kind}</span>
                  {issue.exitCode != null ? <span>{labels.words.exit}={String(issue.exitCode)}</span> : null}
                  {issue.filePath ? (
                    <span>
                      {issue.filePath}
                      {issue.line != null ? `:${issue.line}` : ""}
                      {issue.column != null ? `:${issue.column}` : ""}
                    </span>
                  ) : null}
                </div>
              </button>
            );
          }

          return (
            <div
              key={`${issue.stage}-${issue.summary}-${index}`}
              className={`issue-item issue-item--${issue.severity}`}
              title={issueDetailTitle(issue, labels)}
            >
              <div className="issue-item__headline">
                <span className={`issue-item__severity issue-item__severity--${issue.severity}`}>
                  {issue.severity === "error" ? "E" : issue.severity === "warning" ? "W" : "I"}
                </span>
                <strong>{issue.summary}</strong>
              </div>
              <div className="issue-item__meta">
                <span>{issue.stage}</span>
                <span>{issue.kind}</span>
                {issue.exitCode != null ? <span>{labels.words.exit}={String(issue.exitCode)}</span> : null}
                {issue.filePath ? (
                  <span>
                    {issue.filePath}
                    {issue.line != null ? `:${issue.line}` : ""}
                    {issue.column != null ? `:${issue.column}` : ""}
                  </span>
                ) : null}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}

function issueDetailTitle(issue: TaskIssue, labels?: OutputPanelLabels) {
  return [
    issue.summary,
    issue.detail,
    issue.suggestion ? `${labels?.issues.hintPrefix ?? "hint"}: ${issue.suggestion}` : null,
  ].filter(Boolean).join("\n");
}

function RawLogSections({
  title,
  sections,
  labels,
  highlight,
}: {
  title: string;
  sections: Array<{
    id: string;
    title: string;
    tone: "success" | "error" | "neutral";
    content: string;
    defaultOpen?: boolean;
    autoOpenWhenContent?: boolean;
    terminalSize?: "default" | "short";
    context?: LogSectionContext;
  }>;
  labels: OutputPanelLabels;
  highlight: LogHighlight | null;
}) {
  return (
    <section className="raw-log-card">
      <div className="output-summary__headline">
        <strong>{title}</strong>
        <span>{labels.summary.sections(sections.length)}</span>
      </div>
      <div className="raw-log-sections">
        {sections.map((section) => (
          <RawLogSection
            key={section.id}
            title={section.title}
            tone={section.tone}
            content={section.content}
            defaultOpen={
              section.defaultOpen ?? highlightMatches(section.content, highlight, section.context)
            }
            autoOpenWhenContent={section.autoOpenWhenContent}
            terminalSize={section.terminalSize}
            highlight={highlight}
            labels={labels}
            context={section.context}
          />
        ))}
      </div>
    </section>
  );
}

function RawLogSection({
  title,
  tone,
  content,
  defaultOpen,
  autoOpenWhenContent = false,
  terminalSize = "default",
  highlight,
  labels,
  context,
}: {
  title: string;
  tone: "success" | "error" | "neutral";
  content: string;
  defaultOpen: boolean;
  autoOpenWhenContent?: boolean;
  terminalSize?: "default" | "short";
  highlight: LogHighlight | null;
  labels: OutputPanelLabels;
  context?: LogSectionContext;
}) {
  const [isOpen, setIsOpen] = useState(defaultOpen);

  useEffect(() => {
    if (autoOpenWhenContent && content.trim().length > 0) {
      setIsOpen(true);
    }
  }, [autoOpenWhenContent, content]);

  return (
    <details
      className={`raw-log-section raw-log-section--${tone}`}
      open={isOpen}
      onToggle={(event) => setIsOpen(event.currentTarget.open)}
    >
      <summary aria-label={`${title} ${isOpen ? labels.logs.open : labels.logs.closed}`}>
        <span className="raw-log-section__summary-main">
          <ChevronRight
            className="raw-log-section__chevron"
            size={15}
            strokeWidth={2}
            aria-hidden="true"
          />
          <span className="raw-log-section__title">{title}</span>
          <span className="raw-log-section__state">{isOpen ? labels.logs.open : labels.logs.closed}</span>
        </span>
        <span className="raw-log-section__size">{byteLengthLabel(content)}</span>
      </summary>
      {isOpen ? (
        <TerminalView
          text={content}
          highlight={highlight}
          context={context}
          compact={content === labels.logs.empty}
          size={terminalSize}
        />
      ) : null}
    </details>
  );
}

function TerminalView({
  text,
  highlight,
  context,
  compact = false,
  size = "default",
}: {
  text: string;
  highlight: LogHighlight | null;
  context?: LogSectionContext;
  compact?: boolean;
  size?: "default" | "short";
}) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const pendingTextRef = useRef(text);
  const contextStage = context?.stage ?? null;
  const contextStreamChannel = context?.streamChannel ?? null;

  useEffect(() => {
    const host = hostRef.current;
    if (!host || terminalRef.current) {
      return;
    }
    let disposed = false;
    let resizeObserver: ResizeObserver | null = null;
    let openFrame = window.requestAnimationFrame(() => {
      openFrame = 0;
      if (disposed || !host.isConnected) {
        return;
      }

      const terminal = new Terminal({
        disableStdin: true,
        convertEol: true,
        cursorBlink: false,
        fontFamily: "SF Mono, JetBrains Mono, Menlo, Monaco, monospace",
        fontSize: 12,
        scrollback: 5000,
        theme: {
          background: "#1b1c1f",
          foreground: "#d7dbe2",
          black: "#171819",
          red: "#f48771",
          green: "#4ec9b0",
          yellow: "#f0c15b",
          blue: "#43b4ff",
          magenta: "#c586c0",
          cyan: "#4ec9b0",
          white: "#d7dbe2",
        },
      });
      const fitAddon = new FitAddon();
      terminal.loadAddon(fitAddon);
      terminal.open(host);
      terminalRef.current = terminal;
      fitAddonRef.current = fitAddon;
      writeTerminalText(terminal, pendingTextRef.current, highlight, context);
      fitTerminal(host, fitAddon);
      scrollTerminalToHighlight(terminal, pendingTextRef.current, highlight, context);

      resizeObserver = new ResizeObserver(() => {
        if (!disposed && terminalRef.current === terminal) {
          fitTerminal(host, fitAddon);
        }
      });
      resizeObserver.observe(host);
    });

    return () => {
      disposed = true;
      if (openFrame) {
        window.cancelAnimationFrame(openFrame);
      }
      resizeObserver?.disconnect();
      const terminal = terminalRef.current;
      terminalRef.current = null;
      fitAddonRef.current = null;
      if (terminal) {
        window.setTimeout(() => terminal.dispose(), 0);
      }
    };
  }, [contextStage, contextStreamChannel, highlight]);

  useEffect(() => {
    pendingTextRef.current = text;
    const terminal = terminalRef.current;
    if (!terminal) {
      return;
    }
    writeTerminalText(terminal, text, highlight, context);
    const host = hostRef.current;
    const fitAddon = fitAddonRef.current;
    if (host && fitAddon) {
      fitTerminal(host, fitAddon);
    }
    scrollTerminalToHighlight(terminal, text, highlight, context);
  }, [contextStage, contextStreamChannel, highlight, text]);

  return (
    <div
      ref={hostRef}
      className={`terminal-host terminal-host--xterm${compact ? " terminal-host--compact" : ""}${
        !compact && size === "short" ? " terminal-host--short" : ""
      }`}
    />
  );
}

type LogHighlight = {
  terms: string[];
  stage?: string | null;
  streamChannel?: string | null;
  lineStart?: number | null;
  lineEnd?: number | null;
};

type LogSectionContext = {
  stage?: string | null;
  streamChannel?: string | null;
};

function buildLogHighlight(problem: {
  path: string;
  stage?: string | null;
  message: string;
  streamChannel?: string | null;
  logLineStart?: number | null;
  logLineEnd?: number | null;
}) {
  const terms = [
    problem.message,
    basename(problem.path),
    problem.stage ?? "",
  ]
    .map((term) => term.trim())
    .filter((term) => term.length >= 3);
  if (terms.length === 0 && !problem.logLineStart) {
    return null;
  }
  return {
    terms,
    stage: problem.stage ?? null,
    streamChannel: problem.streamChannel ?? null,
    lineStart: problem.logLineStart ?? null,
    lineEnd: problem.logLineEnd ?? problem.logLineStart ?? null,
  };
}

function highlightMatches(
  text: string,
  highlight: LogHighlight | null,
  context?: LogSectionContext,
) {
  if (!highlight) {
    return false;
  }
  if (highlight.lineStart && highlightAppliesToSection(highlight, context)) {
    return true;
  }
  if (!highlightAppliesToSection(highlight, context)) {
    return false;
  }
  const normalizedText = text.toLowerCase();
  return highlight.terms.some((term) => normalizedText.includes(term.toLowerCase()));
}

function writeTerminalText(
  terminal: Terminal,
  text: string,
  highlight: LogHighlight | null,
  context?: LogSectionContext,
) {
  terminal.clear();
  terminal.write(formatHighlightedLogText(text, highlight, context).replace(/\n/g, "\r\n"));
}

function formatHighlightedLogText(
  text: string,
  highlight: LogHighlight | null,
  context?: LogSectionContext,
) {
  if (!highlight || !highlightAppliesToSection(highlight, context)) {
    return text;
  }
  return text
    .split("\n")
    .map((line, index) => {
      if (!lineShouldHighlight(line, index, highlight)) {
        return line;
      }
      return `\u001b[30;43m${line}\u001b[0m`;
    })
    .join("\n");
}

function scrollTerminalToHighlight(
  terminal: Terminal,
  text: string,
  highlight: LogHighlight | null,
  context?: LogSectionContext,
) {
  if (!highlight || !highlightAppliesToSection(highlight, context)) {
    return;
  }
  if (highlight.lineStart) {
    terminal.scrollToLine(Math.max(0, highlight.lineStart - 3));
    return;
  }
  const lineIndex = text
    .split("\n")
    .findIndex((line, index) => lineShouldHighlight(line, index, highlight));
  if (lineIndex >= 0) {
    terminal.scrollToLine(Math.max(0, lineIndex - 2));
  }
}

function lineShouldHighlight(line: string, index: number, highlight: LogHighlight) {
  const oneBasedLine = index + 1;
  if (
    highlight.lineStart &&
    oneBasedLine >= highlight.lineStart &&
    oneBasedLine <= (highlight.lineEnd ?? highlight.lineStart)
  ) {
    return true;
  }
  return highlight.terms.some((term) => line.toLowerCase().includes(term.toLowerCase()));
}

function highlightAppliesToSection(
  highlight: LogHighlight,
  context?: LogSectionContext,
) {
  if (highlight.stage && context?.stage && highlight.stage !== context.stage) {
    return false;
  }
  if (
    highlight.streamChannel &&
    context?.streamChannel &&
    highlight.streamChannel !== context.streamChannel
  ) {
    return false;
  }
  if (highlight.streamChannel && !context?.streamChannel) {
    return false;
  }
  return true;
}

function basename(path: string) {
  const normalized = path.replace(/\\/g, "/").replace(/\/+$/, "");
  const parts = normalized.split("/");
  return parts[parts.length - 1] || normalized;
}

function fitTerminal(host: HTMLElement, fitAddon: FitAddon) {
  if (!host.isConnected || host.clientWidth === 0 || host.clientHeight === 0) {
    return;
  }
  fitAddon.fit();
}

function CheckSummary({
  result,
  problemsCount,
  taskState,
  labels,
}: {
  result: CheckResult | null;
  problemsCount: number;
  taskState: TaskState;
  labels: OutputPanelLabels;
}) {
  if (!result) {
    return (
      <div className="empty-panel-state">
        <strong>{labels.empty.checkTitle}</strong>
        <p>
          {taskState.phase === "running"
            ? labels.empty.checkRunning
            : labels.empty.checkDescription}
        </p>
      </div>
    );
  }

  return (
    <div className="output-summary__section">
      <div className="output-summary__headline">
        <strong>{result.success ? labels.status.checkOk : labels.status.checkFailed}</strong>
        <span>{result.durationMs}ms</span>
      </div>
      <div className="output-summary__meta">
        <span>{labels.words.exit}={String(result.exitCode)}</span>
        <span>{labels.summary.diagnostics(problemsCount)}</span>
        <span>{labels.summary.issues(deriveCheckIssues(result).length)}</span>
        <span>{result.targetPath}</span>
      </div>
    </div>
  );
}

function RunSummary({
  result,
  taskState,
  labels,
}: {
  result: BuildRunResult | null;
  taskState: TaskState;
  labels: OutputPanelLabels;
}) {
  if (!result || !result.execution) {
    return (
      <div className="empty-panel-state">
        <strong>{labels.empty.runTitle}</strong>
        <p>
          {taskState.phase === "running"
            ? labels.empty.runRunning
            : labels.empty.runDescription}
        </p>
      </div>
    );
  }

  const execution = result.execution;
  return (
    <div className="output-summary__section">
      <div className="output-summary__headline">
        <strong>{execution.success ? labels.status.runOk : labels.status.runFailed}</strong>
        <span>{execution.durationMs}ms</span>
      </div>
      <div className="output-summary__meta">
        <span>{labels.words.exit}={String(execution.exitCode)}</span>
        <span>{labels.summary.issues(deriveExecuteIssues(execution).length)}</span>
        {execution.resourceSummary ? (
          <span>{labels.words.resource}={formatResourceSummary(execution.resourceSummary)}</span>
        ) : null}
        <span>{result.executablePath || labels.revealed.noLocation}</span>
      </div>
    </div>
  );
}

function BuildSummary({
  result,
  taskState,
  labels,
  compact = false,
}: {
  result: BuildRunResult | null;
  taskState: TaskState;
  labels: OutputPanelLabels;
  compact?: boolean;
}) {
  if (!result) {
    return (
      <div className="empty-panel-state">
        <strong>{labels.empty.buildTitle}</strong>
        <p>
          {taskState.phase === "running"
            ? labels.empty.buildRunning
            : labels.empty.buildDescription}
        </p>
      </div>
    );
  }

  if (compact) {
    return (
      <div className="stage-list stage-list--compact">
        {result.stages.map((stage) => (
          <StageCard key={`${stage.stage}-${stage.command}-${stage.durationMs}`} stage={stage} labels={labels} />
        ))}
      </div>
    );
  }

  return (
    <>
      <div className="output-summary__section">
        <div className="output-summary__headline">
          <strong>{result.success ? labels.status.buildRunOk : labels.status.buildRunFailed}</strong>
          <span>{result.durationMs}ms</span>
        </div>
        <div className="output-summary__meta">
          <span>{labels.summary.stages(result.stages.length)}</span>
          <span>{labels.words.execution}={result.execution ? labels.words.available : labels.words.none}</span>
          <span>{labels.summary.issues(deriveBuildIssues(result).length)}</span>
          <span>{result.message}</span>
        </div>
      </div>
      <div className="stage-list">
        {result.stages.map((stage) => (
          <StageCard key={`${stage.stage}-${stage.command}-${stage.durationMs}`} stage={stage} labels={labels} />
        ))}
      </div>
    </>
  );
}

function StageCard({ stage, labels }: { stage: BuildStageResult; labels: OutputPanelLabels }) {
  const issues = deriveStageIssues(stage);
  return (
    <div className={`stage-card${stage.success ? " stage-card--success" : " stage-card--failed"}`}>
      <strong title={stage.stage}>{stage.stage}</strong>
      <span>{stage.success ? labels.words.ok : labels.words.failed}</span>
      <span>{labels.words.exit}={String(stage.exitCode)}</span>
      <span>{stage.durationMs}ms</span>
      {stage.resourceSummary ? <span>{formatResourceSummary(stage.resourceSummary)}</span> : null}
      <span>{labels.summary.issues(issues.length)}</span>
      <span>{labels.words.stderr}={byteLengthLabel(stage.stderr)}</span>
      <code>{[stage.command, ...stage.args].filter(Boolean).join(" ")}</code>
    </div>
  );
}

function SystemSummary({ text, taskState, labels }: { text: string; taskState: TaskState; labels: OutputPanelLabels }) {
  const lineCount = text.trim() ? text.trim().split("\n").length : 0;
  return (
    <div className="output-summary__section">
      <div className="output-summary__headline">
        <strong>{labels.system.title}</strong>
        <span>{labels.summary.lineCount(lineCount)}</span>
      </div>
      <div className="output-summary__meta">
        <span>{labels.system.description}</span>
        <span>{taskState.summary}</span>
      </div>
    </div>
  );
}

function deriveFailureSummary(
  channel: OutputChannel,
  checkResult: CheckResult | null,
  buildResult: BuildRunResult | null,
  labels: OutputPanelLabels,
) {
  if (channel === "check" && checkResult && !checkResult.success) {
    const issue = deriveCheckIssues(checkResult)[0];
    return {
      title: labels.status.checkFailed,
      stage: `${labels.words.stage}=${issue?.stage ?? "check"}`,
      summary: issue?.summary ?? labels.summary.checkFailed,
      path: issue?.filePath ?? checkResult.targetPath,
      exitCode: `${labels.words.exit}=${String(checkResult.exitCode)}`,
      durationMs: `${checkResult.durationMs}ms`,
    };
  }

  if (channel === "build" && buildResult && !buildResult.success) {
    const issue = deriveBuildIssues(buildResult)[0];
    return {
      title: labels.status.buildRunFailed,
      stage: `${labels.words.stage}=${issue?.stage ?? firstFailedStage(buildResult)?.stage ?? "build"}`,
      summary: issue?.summary ?? buildResult.message,
      path: issue?.filePath ?? buildResult.targetPath,
      exitCode: `${labels.words.exit}=${issue?.exitCode != null ? String(issue.exitCode) : String(firstFailedStage(buildResult)?.exitCode)}`,
      durationMs: `${buildResult.durationMs}ms`,
    };
  }

  if (channel === "run" && buildResult?.execution && !buildResult.execution.success) {
    const issue = deriveRunIssues(buildResult)[0];
    return {
      title: labels.status.runFailed,
      stage: `${labels.words.stage}=${issue?.stage ?? "run"}`,
      summary: issue?.summary ?? labels.summary.runFailed,
      path: issue?.filePath ?? buildResult.executablePath,
      exitCode:
        issue?.exitCode != null
          ? `${labels.words.exit}=${String(issue.exitCode)}`
          : `${labels.words.exit}=${String(buildResult.execution.exitCode)}`,
      durationMs: `${buildResult.execution.durationMs}ms`,
    };
  }

  return null;
}

function firstFailedStage(result: BuildRunResult) {
  return result.stages.find((stage) => !stage.success) ?? null;
}

function formatStageMetadataSection(stage: BuildStageResult) {
  return [
    `[stage:${stage.stage}] success=${stage.success} exit=${String(stage.exitCode)} duration=${stage.durationMs}ms`,
    `command=${[stage.command, ...stage.args].filter(Boolean).join(" ")}`,
  ].join("\n");
}

function TaskFacts({ taskState, labels }: { taskState: TaskState; labels: OutputPanelLabels }) {
  return (
    <div className="output-summary__section">
      <div className="output-summary__headline">
        <strong>{labels.facts.task}</strong>
        <span>{taskState.summary}</span>
      </div>
      <div className="output-summary__meta">
        <span>{labels.facts.target}={taskState.targetPath ?? labels.facts.none}</span>
        <span>{labels.facts.started}={taskState.startedAt ?? "-"}</span>
        <span>{labels.facts.finished}={taskState.finishedAt ?? "-"}</span>
        <span>{labels.facts.duration}={taskState.durationMs != null ? `${taskState.durationMs}ms` : "-"}</span>
      </div>
    </div>
  );
}

function TaskResultHistory({
  entries,
  labels,
}: {
  entries: TaskResultHistoryEntry[];
  labels: OutputPanelLabels;
}) {
  const visibleEntries = entries.slice(0, 5);
  return (
    <div className="output-summary__section output-history">
      <div className="output-summary__headline">
        <strong>{labels.history.title}</strong>
        <span>{visibleEntries.length}</span>
      </div>
      {visibleEntries.length > 0 ? (
        <ul className="output-history__list">
          {visibleEntries.map((entry) => (
            <li key={`${entry.task}-${entry.runId}`} className="output-history__item">
              <span className={`output-history__phase output-history__phase--${entry.phase}`}>
                {entry.success ? labels.words.ok : labels.words.failed}
              </span>
              <span>{entry.task}</span>
              <span>{labels.history.run} #{shortRunId(entry.runId)}</span>
              <span title={entry.targetPath ?? ""}>
                {labels.history.target}={entry.targetPath ? basename(entry.targetPath) : labels.facts.none}
              </span>
              <span>{labels.history.finished}={entry.finishedAt}</span>
              <span>
                {labels.history.duration}={entry.durationMs != null ? `${entry.durationMs}ms` : "-"}
              </span>
              {entry.resourceSummary ? (
                <span>{labels.words.resource}={formatResourceSummary(entry.resourceSummary)}</span>
              ) : null}
            </li>
          ))}
        </ul>
      ) : (
        <p className="output-history__empty">{labels.history.empty}</p>
      )}
    </div>
  );
}

function shortRunId(runId: string) {
  const parts = runId.split("-");
  return parts.length >= 2 ? parts.slice(-2).join("-") : runId;
}

function formatResourceSummary(summary: ResourceUsageSummary) {
  const cpu = summary.maxCpuPercent == null ? "CPU -" : `CPU ${formatCpu(summary.maxCpuPercent)}`;
  const memory =
    summary.peakMemoryBytes == null ? "Peak -" : `Peak ${formatBytes(summary.peakMemoryBytes)}`;
  return `${cpu} / ${memory}`;
}

function formatCpu(value: number) {
  return `${value.toFixed(value >= 10 ? 0 : 1)}%`;
}

function formatBytes(value: number) {
  const mib = value / 1024 / 1024;
  if (mib < 1024) {
    return `${mib.toFixed(mib >= 100 ? 0 : 1)}MiB`;
  }
  return `${(mib / 1024).toFixed(2)}GiB`;
}

function lineCountLabel(text: string, labels: OutputPanelLabels) {
  const count = text.trim() ? text.trim().split("\n").length : 0;
  return labels.summary.lineCount(count);
}

function byteLengthLabel(text: string) {
  return `${new TextEncoder().encode(text).length}B`;
}

function phaseTone(phase: TaskState["phase"]) {
  switch (phase) {
    case "running":
      return "warning";
    case "succeeded":
      return "success";
    case "failed":
      return "error";
    case "idle":
    default:
      return "neutral";
  }
}
