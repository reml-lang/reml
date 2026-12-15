import { create } from "zustand";
import type { BuildRunResult, CheckResult, ExecutionTaskResult, TaskEventPayload } from "../types";
import type { ResourceUsageSummary } from "../../../shared/resourceMonitorModel";
import { redactExecutionAuditValue } from "../../../shared/executionAuditModel";

export type OutputChannel = "check" | "build" | "run" | "system";
export type TaskKind = "check" | "build" | "run";
export type TaskPhase = "idle" | "running" | "succeeded" | "failed";

export type ChannelState = {
  lines: string[];
  updatedAt: string | null;
};

export type TaskState = {
  phase: TaskPhase;
  runId: string | null;
  targetPath: string | null;
  summary: string;
  startedAt: string | null;
  finishedAt: string | null;
  durationMs: number | null;
};

export type TaskResultHistoryEntry = {
  runId: string;
  task: TaskKind;
  targetPath: string | null;
  phase: Exclude<TaskPhase, "idle" | "running">;
  success: boolean;
  summary: string;
  startedAt: string | null;
  finishedAt: string;
  durationMs: number | null;
  exitCode?: number | null;
  resourceSummary?: ResourceUsageSummary | null;
};

export type ExecutionState = {
  activeChannel: OutputChannel;
  channels: Record<OutputChannel, ChannelState>;
  tasks: Record<TaskKind, TaskState>;
  resultHistory: Record<TaskKind, TaskResultHistoryEntry[]>;
  checkResult: CheckResult | null;
  buildResult: BuildRunResult | null;
  executionResult: ExecutionTaskResult | null;
  setActiveChannel: (channel: OutputChannel) => void;
  startTask: (task: TaskKind, targetPath: string) => void;
  failTask: (task: TaskKind, message: string) => void;
  finishCheck: (result: CheckResult) => void;
  finishBuildRun: (result: BuildRunResult) => void;
  finishExecution: (result: ExecutionTaskResult) => void;
  ingestTaskEvent: (event: TaskEventPayload) => void;
  appendChannelLog: (channel: OutputChannel, line: string | string[]) => void;
  appendSystemLog: (line: string | string[]) => void;
  getChannelText: (channel: OutputChannel) => string;
  clearResultsForPath: (path: string) => void;
  clearResultsForPathTree: (path: string) => void;
  clearWorkspaceResults: () => void;
};

const CHANNEL_HEADERS: Record<OutputChannel, string> = {
  check: "[check]",
  build: "[build]",
  run: "[run]",
  system: "[system]",
};

const INITIAL_TASK_STATE: TaskState = {
  phase: "idle",
  runId: null,
  targetPath: null,
  summary: "待機中",
  startedAt: null,
  finishedAt: null,
  durationMs: null,
};

export const useExecutionStore = create<ExecutionState>((set, get) => ({
  activeChannel: "system",
  channels: {
    check: { lines: [CHANNEL_HEADERS.check, "no result"], updatedAt: null },
    build: { lines: [CHANNEL_HEADERS.build, "no result"], updatedAt: null },
    run: { lines: [CHANNEL_HEADERS.run, "no result"], updatedAt: null },
    system: {
      lines: [CHANNEL_HEADERS.system, "Reml IDE output initialized"],
      updatedAt: nowIsoString(),
    },
  },
  tasks: {
    check: { ...INITIAL_TASK_STATE },
    build: { ...INITIAL_TASK_STATE },
    run: { ...INITIAL_TASK_STATE },
  },
  resultHistory: {
    check: [],
    build: [],
    run: [],
  },
  checkResult: null,
  buildResult: null,
  executionResult: null,
  setActiveChannel: (channel) => set({ activeChannel: channel }),
  startTask: (task, targetPath) =>
    set((state) => {
      const startedAt = nowIsoString();
      const runId = createTaskRunId(task);
      const nextState = {
        ...state,
        tasks: {
          ...state.tasks,
          [task]: {
            phase: "running" as const,
            runId,
            targetPath,
            summary: `${task} 実行中`,
            startedAt,
            finishedAt: null,
            durationMs: null,
          },
        },
      };

      if (task === "check") {
        nextState.channels = {
          ...state.channels,
          check: {
            lines: [CHANNEL_HEADERS.check, `[task] started ${startedAt}`, `run_id=${runId}`, `target=${targetPath}`],
            updatedAt: startedAt,
          },
        };
      }

      if (task === "build") {
        nextState.channels = {
          ...nextState.channels,
          build: {
            lines: [CHANNEL_HEADERS.build, `[task] started ${startedAt}`, `run_id=${runId}`, `target=${targetPath}`],
            updatedAt: startedAt,
          },
          run: {
            lines: [
              CHANNEL_HEADERS.run,
              "[task] waiting for executable result",
              `run_id=${runId}`,
              `target=${targetPath}`,
            ],
            updatedAt: startedAt,
          },
        };
        nextState.tasks.run = {
          phase: "running",
          runId,
          targetPath,
          summary: "run 待機中",
          startedAt,
          finishedAt: null,
          durationMs: null,
        };
      }

      if (task === "run") {
        nextState.channels = {
          ...nextState.channels,
          run: {
            lines: [CHANNEL_HEADERS.run, `[task] started ${startedAt}`, `run_id=${runId}`, `target=${targetPath}`],
            updatedAt: startedAt,
          },
        };
      }

      return nextState;
    }),
  failTask: (task, message) =>
    set((state) => {
      const finishedAt = nowIsoString();
      const nextTasks = {
        ...state.tasks,
        [task]: {
          ...state.tasks[task],
          phase: "failed" as const,
          summary: message,
          finishedAt,
        },
      };
      const failedRunId = state.tasks[task].runId ?? createTaskRunId(task);
      nextTasks[task].runId = failedRunId;

      if (task === "build") {
        nextTasks.run = {
          ...state.tasks.run,
          phase: "failed",
          runId: state.tasks.run.runId ?? failedRunId,
          summary: "build が失敗したため run は未実行",
          finishedAt,
        };
      }

      return {
        tasks: nextTasks,
        resultHistory: {
          ...state.resultHistory,
          [task]: prependHistory(state.resultHistory[task], {
            runId: failedRunId,
            task,
            targetPath: state.tasks[task].targetPath,
            phase: "failed",
            success: false,
            summary: message,
            startedAt: state.tasks[task].startedAt,
            finishedAt,
            durationMs: state.tasks[task].durationMs,
          }),
        },
        channels: {
          ...state.channels,
          [task]: appendLines(state.channels[task], [`[task] failed ${finishedAt}`, message], finishedAt),
          system: appendLines(
            state.channels.system,
            [`[${task}] failed ${state.tasks[task].targetPath ?? ""} ${message}`.trim()],
            finishedAt,
          ),
        },
      };
    }),
  finishCheck: (result) =>
    set((state) => {
      const finishedAt = nowIsoString();
      const runId = state.tasks.check.runId ?? createTaskRunId("check");
      return {
        checkResult: result,
        resultHistory: {
          ...state.resultHistory,
          check: prependHistory(state.resultHistory.check, {
            runId,
            task: "check",
            targetPath: result.targetPath,
            phase: result.success ? "succeeded" : "failed",
            success: result.success,
            summary: result.success ? "check 成功" : "check 失敗",
            startedAt: state.tasks.check.startedAt,
            finishedAt,
            durationMs: result.durationMs,
            exitCode: result.exitCode,
          }),
        },
        channels: {
          ...state.channels,
          check: {
            lines: formatCheckChannel(result, finishedAt, runId),
            updatedAt: finishedAt,
          },
          system: appendLines(
            state.channels.system,
            [`[check] ${result.success ? "ok" : "failed"} ${result.targetPath}`],
            finishedAt,
          ),
        },
        tasks: {
          ...state.tasks,
          check: {
            phase: result.success ? "succeeded" : "failed",
            runId,
            targetPath: result.targetPath,
            summary: result.success ? "check 成功" : "check 失敗",
            startedAt: state.tasks.check.startedAt,
            finishedAt,
            durationMs: result.durationMs,
          },
        },
      };
    }),
  finishBuildRun: (result) =>
    set((state) => {
      const finishedAt = nowIsoString();
      const runId = state.tasks.build.runId ?? state.tasks.run.runId ?? createTaskRunId("build");
      const runSuccess = Boolean(result.execution?.success);
      return {
        buildResult: result,
        resultHistory: {
          ...state.resultHistory,
          build: prependHistory(state.resultHistory.build, {
            runId,
            task: "build",
            targetPath: result.targetPath,
            phase: result.success ? "succeeded" : "failed",
            success: result.success,
            summary: result.message,
            startedAt: state.tasks.build.startedAt,
            finishedAt,
            durationMs: result.durationMs,
            exitCode: firstBuildExitCode(result),
            resourceSummary: aggregateResourceSummaries(
              result.stages.map((stage) => stage.resourceSummary),
            ),
          }),
          run: prependHistory(state.resultHistory.run, {
            runId,
            task: "run",
            targetPath: result.executablePath || result.targetPath,
            phase: runSuccess ? "succeeded" : "failed",
            success: runSuccess,
            summary: result.execution
              ? runSuccess
                ? "run 成功"
                : "run 失敗"
              : "run 結果なし",
            startedAt: state.tasks.run.startedAt,
            finishedAt,
            durationMs: result.execution?.durationMs ?? null,
            exitCode: result.execution?.exitCode ?? null,
            resourceSummary: result.execution?.resourceSummary ?? null,
          }),
        },
        channels: {
          ...state.channels,
          build: {
            lines: formatBuildChannel(result, finishedAt, runId),
            updatedAt: finishedAt,
          },
          run: {
            lines: formatRunChannel(result, finishedAt, runId),
            updatedAt: finishedAt,
          },
          system: appendLines(
            state.channels.system,
            [
              `[build] ${result.success ? "ok" : "failed"} ${result.targetPath}`,
              `[run] ${runSuccess ? "ok" : "failed"} ${result.executablePath || result.targetPath}`,
            ],
            finishedAt,
          ),
        },
        tasks: {
          ...state.tasks,
          build: {
            phase: result.success ? "succeeded" : "failed",
            runId,
            targetPath: result.targetPath,
            summary: result.message,
            startedAt: state.tasks.build.startedAt,
            finishedAt,
            durationMs: result.durationMs,
          },
          run: {
            phase: runSuccess ? "succeeded" : "failed",
            runId,
            targetPath: result.executablePath || result.targetPath,
            summary: result.execution
              ? runSuccess
                ? "run 成功"
                : "run 失敗"
              : "run 結果なし",
            startedAt: state.tasks.run.startedAt,
            finishedAt,
            durationMs: result.execution?.durationMs ?? null,
          },
        },
      };
    }),
  finishExecution: (result) =>
    set((state) => {
      const finishedAt = nowIsoString();
      const runId = state.tasks.run.runId ?? result.runId ?? createTaskRunId("run");
      const infrastructureSucceeded = result.taskCompleted
        && result.outcome.termination !== "rejected"
        && result.outcome.termination !== "internal_failure"
        && result.outcome.termination !== "timed_out";
      const programSucceeded = infrastructureSucceeded
        && result.outcome.termination === "exited"
        && result.outcome.exit_status === 0;
      const summary = executionSummary(result);
      return {
        executionResult: result,
        resultHistory: {
          ...state.resultHistory,
          run: prependHistory(state.resultHistory.run, {
            runId,
            task: "run",
            targetPath: result.targetPath,
            phase: infrastructureSucceeded ? "succeeded" : "failed",
            success: programSucceeded,
            summary,
            startedAt: state.tasks.run.startedAt,
            finishedAt,
            durationMs: result.durationMs,
            exitCode: result.outcome.exit_status ?? result.processExitCode ?? null,
          }),
        },
        channels: {
          ...state.channels,
          run: {
            lines: formatExecutionChannel(result, finishedAt, runId),
            updatedAt: finishedAt,
          },
          system: appendLines(
            state.channels.system,
            [`[run:${result.outcome.engine}] ${infrastructureSucceeded ? "completed" : "failed"} ${result.targetPath} (${summary})`],
            finishedAt,
          ),
        },
        tasks: {
          ...state.tasks,
          run: {
            phase: infrastructureSucceeded ? "succeeded" : "failed",
            runId,
            targetPath: result.targetPath,
            summary,
            startedAt: state.tasks.run.startedAt,
            finishedAt,
            durationMs: result.durationMs,
          },
        },
      };
    }),
  ingestTaskEvent: (event) =>
    set((state) => {
      const outputChannel = normalizeOutputChannel(event.outputChannel);
      const taskKind = normalizeTaskKind(event.taskKind);
      const timestamp = new Date(event.timestampUnixMs).toISOString();
      const prefix = event.streamChannel === "system"
        ? "[event]"
        : `[${event.streamChannel}]`;
      const lines = normalizeLines(event.line).map((line) => `${prefix} ${line}`);
      const nextTasks = { ...state.tasks };

      if (taskKind) {
        nextTasks[taskKind] = {
          ...nextTasks[taskKind],
          runId: event.taskId || nextTasks[taskKind].runId,
          phase: normalizeTaskPhase(event.phase, nextTasks[taskKind].phase),
          summary: event.line.split("\n")[0] || nextTasks[taskKind].summary,
          finishedAt:
            event.phase === "succeeded" || event.phase === "failed"
              ? timestamp
              : nextTasks[taskKind].finishedAt,
        };
      }

      return {
        tasks: nextTasks,
        channels: {
          ...state.channels,
          [outputChannel]: appendLines(state.channels[outputChannel], lines, timestamp),
        },
      };
    }),
  appendChannelLog: (channel, line) =>
    set((state) => ({
      channels: {
        ...state.channels,
        [channel]: appendLines(state.channels[channel], normalizeLines(line)),
      },
    })),
  appendSystemLog: (line) =>
    set((state) => ({
      channels: {
        ...state.channels,
        system: appendLines(state.channels.system, normalizeLines(line)),
      },
    })),
  getChannelText: (channel) => get().channels[channel].lines.join("\n"),
  clearResultsForPath: (path) =>
    set((state) => clearResultsMatchingPath(state, path, false)),
  clearResultsForPathTree: (path) =>
    set((state) => clearResultsMatchingPath(state, path, true)),
  clearWorkspaceResults: () =>
    set((state) => ({
      checkResult: null,
      buildResult: null,
      executionResult: null,
      tasks: {
        check: { ...INITIAL_TASK_STATE },
        build: { ...INITIAL_TASK_STATE },
        run: { ...INITIAL_TASK_STATE },
      },
      resultHistory: {
        check: [],
        build: [],
        run: [],
      },
      channels: {
        ...state.channels,
        check: { lines: [CHANNEL_HEADERS.check, "workspace closed"], updatedAt: nowIsoString() },
        build: { lines: [CHANNEL_HEADERS.build, "workspace closed"], updatedAt: nowIsoString() },
        run: { lines: [CHANNEL_HEADERS.run, "workspace closed"], updatedAt: nowIsoString() },
      },
    })),
}));

function clearResultsMatchingPath(
  state: ExecutionState,
  path: string,
  includeTree: boolean,
): Partial<ExecutionState> {
  const invalidatedAt = nowIsoString();
  const checkMatches = state.checkResult
    ? pathMatches(state.checkResult.targetPath, path, includeTree)
    : false;
  const buildMatches = state.buildResult
      ? [
          state.buildResult.targetPath,
          state.buildResult.executablePath,
        ].some((candidate) => pathMatches(candidate, path, includeTree))
      : false;
  const executionMatches = state.executionResult
    ? pathMatches(state.executionResult.targetPath, path, includeTree)
    : false;

  if (!checkMatches && !buildMatches && !executionMatches) {
    return {};
  }

  const nextTasks = { ...state.tasks };
  const nextChannels = { ...state.channels };
  const nextState: Partial<ExecutionState> = {
    tasks: nextTasks,
    channels: nextChannels,
  };

  if (checkMatches) {
    nextState.checkResult = null;
    nextTasks.check = { ...INITIAL_TASK_STATE, summary: "check result invalidated" };
    nextChannels.check = {
      lines: [CHANNEL_HEADERS.check, `[task] invalidated ${invalidatedAt}`, `path=${path}`],
      updatedAt: invalidatedAt,
    };
  }

  if (buildMatches) {
    nextState.buildResult = null;
    nextTasks.build = { ...INITIAL_TASK_STATE, summary: "build result invalidated" };
    nextTasks.run = { ...INITIAL_TASK_STATE, summary: "run result invalidated" };
    nextChannels.build = {
      lines: [CHANNEL_HEADERS.build, `[task] invalidated ${invalidatedAt}`, `path=${path}`],
      updatedAt: invalidatedAt,
    };
    nextChannels.run = {
      lines: [CHANNEL_HEADERS.run, `[task] invalidated ${invalidatedAt}`, `path=${path}`],
      updatedAt: invalidatedAt,
    };
  }

  if (executionMatches) {
    nextState.executionResult = null;
    nextTasks.run = { ...INITIAL_TASK_STATE, summary: "run result invalidated" };
    nextChannels.run = {
      lines: [CHANNEL_HEADERS.run, `[task] invalidated ${invalidatedAt}`, `path=${path}`],
      updatedAt: invalidatedAt,
    };
  }

  nextChannels.system = appendLines(
    state.channels.system,
    [`[task] invalidated results for ${path}`],
    invalidatedAt,
  );

  return nextState;
}

function pathMatches(candidate: string | null | undefined, path: string, includeTree: boolean) {
  if (!candidate) {
    return false;
  }
  const normalizedCandidate = candidate.replace(/\/+$/, "");
  const normalizedPath = path.replace(/\/+$/, "");
  return includeTree
    ? normalizedCandidate === normalizedPath || normalizedCandidate.startsWith(`${normalizedPath}/`)
    : normalizedCandidate === normalizedPath;
}

function normalizeOutputChannel(channel: string): OutputChannel {
  return channel === "check" || channel === "build" || channel === "run" || channel === "system"
    ? channel
    : "system";
}

function normalizeTaskKind(kind: string): TaskKind | null {
  return kind === "check" || kind === "build" || kind === "run" ? kind : null;
}

function normalizeTaskPhase(phase: string, fallback: TaskPhase): TaskPhase {
  switch (phase) {
    case "running":
    case "succeeded":
    case "failed":
      return phase;
    default:
      return fallback;
  }
}

function formatCheckChannel(result: CheckResult, finishedAt: string, runId?: string | null) {
  return [
    CHANNEL_HEADERS.check,
    `[task] finished ${finishedAt}`,
    `run_id=${runId ?? "-"}`,
    `target=${result.targetPath}`,
    `success=${result.success} exit_code=${String(result.exitCode)} duration_ms=${result.durationMs}`,
    "",
    "[stdout]",
    result.stdout || "(empty)",
    "",
    "[stderr]",
    result.stderr || "(empty)",
  ];
}

function formatBuildChannel(result: BuildRunResult, finishedAt: string, runId?: string | null) {
  const lines = [
    CHANNEL_HEADERS.build,
    `[task] finished ${finishedAt}`,
    `run_id=${runId ?? "-"}`,
    `target=${result.targetPath}`,
    `success=${result.success} message=${result.message} duration_ms=${result.durationMs}`,
    "",
  ];

  for (const stage of result.stages) {
    lines.push(
      `[stage:${stage.stage}] success=${stage.success} exit_code=${String(stage.exitCode)} duration_ms=${stage.durationMs}`,
      `command=${[stage.command, ...stage.args].filter(Boolean).join(" ")}`,
      "[stdout]",
      stage.stdout || "(empty)",
      "[stderr]",
      stage.stderr || "(empty)",
      "",
    );
  }

  return lines;
}

function formatRunChannel(result: BuildRunResult, finishedAt: string, runId?: string | null) {
  const execution = result.execution;
  if (!execution) {
    return [
      CHANNEL_HEADERS.run,
      `[task] finished ${finishedAt}`,
      `run_id=${runId ?? "-"}`,
      "no execution result",
    ];
  }

  return [
    CHANNEL_HEADERS.run,
    `[task] finished ${finishedAt}`,
    `run_id=${runId ?? "-"}`,
    `executable=${result.executablePath}`,
    `success=${execution.success} exit_code=${String(execution.exitCode)} duration_ms=${execution.durationMs}`,
    "",
    "[stdout]",
    execution.stdout || "(empty)",
    "",
    "[stderr]",
    execution.stderr || "(empty)",
  ];
}

function executionSummary(result: ExecutionTaskResult) {
  const outcome = result.outcome;
  if (outcome.termination === "exited") {
    return outcome.exit_status === 0 ? "run 成功" : `program exited ${String(outcome.exit_status)}`;
  }
  return `run ${outcome.termination}`;
}

function formatExecutionChannel(result: ExecutionTaskResult, finishedAt: string, runId?: string | null) {
  const outcome = result.outcome;
  const lines = [
    CHANNEL_HEADERS.run,
    `[task] finished ${finishedAt}`,
    `run_id=${runId ?? "-"}`,
    `target=${result.targetPath}`,
    `engine=${outcome.engine} profile=${outcome.profile}`,
    `termination=${outcome.termination} exit_status=${String(outcome.exit_status)} duration_ms=${result.durationMs}`,
    `cache_status=${outcome.cache_status} artifact_directory=${outcome.artifact_directory ?? "-"}`,
    "",
    "[stdout]",
    outcome.stdout || "(empty)",
    "",
    "[stderr]",
    outcome.stderr || "(empty)",
  ];
  if (outcome.diagnostics.length > 0) {
    lines.push("", "[diagnostics]", ...outcome.diagnostics.map((item) => `${item.code}: ${item.message}`));
  }
  if (outcome.timings.length > 0) {
    lines.push("", "[timings]", ...outcome.timings.map((item) => `${item.stage}: ${item.elapsed_ns}ns`));
  }
  if (outcome.audit.length > 0) {
    lines.push(
      "",
      "[audit]",
      ...outcome.audit.slice(0, 1000).map((item) => JSON.stringify(redactExecutionAuditValue(item))),
    );
    if (outcome.audit.length > 1000) {
      lines.push(`[audit] ${outcome.audit.length - 1000} additional entries omitted`);
    }
  }
  return lines;
}


function appendLines(state: ChannelState, lines: string[], updatedAt = nowIsoString()): ChannelState {
  return {
    lines: [...state.lines, ...lines],
    updatedAt,
  };
}

function prependHistory(
  entries: TaskResultHistoryEntry[],
  entry: TaskResultHistoryEntry,
): TaskResultHistoryEntry[] {
  return [
    entry,
    ...entries.filter((candidate) => candidate.runId !== entry.runId),
  ].slice(0, 20);
}

function createTaskRunId(task: TaskKind) {
  return `${task}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

function firstBuildExitCode(result: BuildRunResult) {
  return result.stages.find((stage) => !stage.success)?.exitCode ?? null;
}

function aggregateResourceSummaries(
  summaries: Array<ResourceUsageSummary | null | undefined>,
): ResourceUsageSummary | null {
  const present = summaries.filter((summary): summary is ResourceUsageSummary => Boolean(summary));
  if (present.length === 0) {
    return null;
  }
  const sampleCount = present.reduce((total, summary) => total + summary.sampleCount, 0);
  const weightedAverageCpu =
    sampleCount > 0
      ? present.reduce(
        (total, summary) =>
          total + (summary.averageCpuPercent ?? 0) * summary.sampleCount,
        0,
      ) / sampleCount
      : null;
  return {
    maxCpuPercent: maxNullable(present.map((summary) => summary.maxCpuPercent)),
    averageCpuPercent: weightedAverageCpu,
    peakMemoryBytes: maxNullable(present.map((summary) => summary.peakMemoryBytes)),
    lastMemoryBytes: present[present.length - 1]?.lastMemoryBytes ?? null,
    sampleCount,
  };
}

function maxNullable(values: Array<number | null>) {
  const numbers = values.filter((value): value is number => value != null);
  return numbers.length > 0 ? Math.max(...numbers) : null;
}

function normalizeLines(line: string | string[]) {
  return Array.isArray(line)
    ? line.flatMap((entry) => String(entry).split("\n"))
    : String(line).split("\n");
}

function nowIsoString() {
  return new Date().toISOString();
}
