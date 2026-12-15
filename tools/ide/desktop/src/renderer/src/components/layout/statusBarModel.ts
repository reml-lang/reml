import type { StatusBarItem } from "./StatusBar";
import type { OutputChannel, TaskState } from "@/stores/executionStore";
import { REML_LANGUAGE_ID } from "@/language/remlLanguage";
import type {
  GitStatusResult,
  ProblemEntry,
  ProjectIndexStatus,
} from "@/types";

type StatusProblemSummary = {
  errors: number;
  warnings: number;
  infos: number;
  stale: number;
  running: number;
};

type StatusExecutionTasks = {
  check: TaskState;
  build: TaskState;
  run: TaskState;
};

type TaskChannelKey = Extract<OutputChannel, "check" | "build" | "run">;

export type StatusBarModelLabels = {
  openSourceControl: string;
  openProblems: string;
  gitChanges: (count: number) => string;
  problems: {
    errors: (count: number) => string;
    warnings: (count: number) => string;
    errorsAndWarnings: (errors: number, warnings: number) => string;
    running: string;
    stale: (count: number) => string;
    clear: string;
  };
  projectIndex: {
    building: string;
    buildingTitle: string;
    failed: string;
    truncated: string;
    ready: (symbolCount: number) => string;
    title: (remlFileCount: number, dependencyCount: number) => string;
  };
  tasks: Record<TaskChannelKey, string>;
  taskPhase: Record<Exclude<TaskState["phase"], "idle">, string>;
  lsp: {
    backendError: string;
    error: string;
    ready: string;
    inactive: string;
  };
  save: {
    saved: string;
    unsaved: string;
  };
  resource: {
    warnings: (count: number) => string;
    tracked: (count: number) => string;
    disabled: string;
    title: string;
  };
};

export function buildStatusBarItems({
  rootPath,
  gitStatus,
  lspStatus,
  backendLabel,
  projectIndexStatus,
  problems,
  executionTasks,
  labels,
  languageId,
  cursorLabel,
  saveState,
  resourceStatus,
  onOpenSourceControl,
  onOpenProblems,
  onOpenTask,
  onOpenResourceMonitor,
}: {
  rootPath: string | null;
  gitStatus: GitStatusResult | null;
  lspStatus: string;
  backendLabel: string;
  projectIndexStatus: ProjectIndexStatus;
  problems: ProblemEntry[];
  executionTasks: StatusExecutionTasks;
  labels: StatusBarModelLabels;
  languageId: string | null;
  cursorLabel: string | null;
  saveState: "saved" | "unsaved" | null;
  resourceStatus: {
    enabled: boolean;
    warningCount: number;
    trackedCount: number;
  };
  onOpenSourceControl: () => void;
  onOpenProblems: () => void;
  onOpenTask: (channel: TaskChannelKey) => void;
  onOpenResourceMonitor: () => void;
}): { left: StatusBarItem[]; right: StatusBarItem[] } {
  const left: StatusBarItem[] = [];
  const right: StatusBarItem[] = [];
  const workspaceName = rootPath ? basename(rootPath) : null;

  if (workspaceName) {
    left.push({
      id: "workspace",
      label: workspaceName,
      title: rootPath ?? workspaceName,
      icon: "index",
      priority: "optional",
    });
  }

  if (gitStatus?.isRepository && gitStatus.branch) {
    const changeCount = gitStatus.entries.length;
    left.push({
      id: "git",
      label: changeCount > 0 ? `${gitStatus.branch}  ${labels.gitChanges(changeCount)}` : gitStatus.branch,
      title: labels.openSourceControl,
      icon: "git",
      priority: "primary",
      tone: changeCount > 0 ? "warning" : "neutral",
      onClick: onOpenSourceControl,
    });
  }

  left.push({
    id: "lsp",
    label: formatLspStatusLabel(lspStatus, backendLabel, labels),
    title: lspStatus,
    icon: "lsp",
    priority: "primary",
    tone: toneForLspStatus(lspStatus, backendLabel),
  });

  const indexItem = formatProjectIndexStatusItem(projectIndexStatus, labels);
  if (indexItem) {
    left.push(indexItem);
  }

  const taskItem = formatExecutionTaskStatusItem(executionTasks, labels, onOpenTask);
  if (taskItem) {
    left.push(taskItem);
  }

  right.push(formatProblemsStatusItem(summarizeProblems(problems), labels, onOpenProblems));

  if (saveState) {
    const saveLabel = saveState === "unsaved" ? labels.save.unsaved : labels.save.saved;
    right.push({
      id: "save",
      label: saveLabel,
      icon: "save",
      priority: "secondary",
      tone: saveState === "unsaved" ? "warning" : "neutral",
    });
  }

  if (!resourceStatus.enabled) {
    right.push({
      id: "resource",
      label: labels.resource.disabled,
      title: labels.resource.title,
      icon: "resource",
      priority: "optional",
      tone: "warning",
      onClick: onOpenResourceMonitor,
    });
  } else if (resourceStatus.warningCount > 0) {
    right.push({
      id: "resource",
      label: labels.resource.warnings(resourceStatus.warningCount),
      title: labels.resource.title,
      icon: "resource",
      priority: "primary",
      tone: "warning",
      onClick: onOpenResourceMonitor,
    });
  } else if (resourceStatus.trackedCount > 0) {
    right.push({
      id: "resource",
      label: labels.resource.tracked(resourceStatus.trackedCount),
      title: labels.resource.title,
      icon: "resource",
      priority: "optional",
      tone: "neutral",
      onClick: onOpenResourceMonitor,
    });
  }

  if (languageId) {
    right.push({
      id: "language",
      label: languageLabel(languageId),
      icon: "language",
      priority: "secondary",
    });
  }

  if (cursorLabel) {
    right.push({
      id: "cursor",
      label: cursorLabel,
      icon: "cursor",
      priority: "primary",
    });
  }

  return { left, right };
}

function summarizeProblems(problems: ProblemEntry[]): StatusProblemSummary {
  const summary: StatusProblemSummary = {
    errors: 0,
    warnings: 0,
    infos: 0,
    stale: 0,
    running: 0,
  };
  for (const problem of problems) {
    if (problem.severity === 1) {
      summary.errors += 1;
    } else if (problem.severity === 2) {
      summary.warnings += 1;
    } else {
      summary.infos += 1;
    }
    if (problem.freshness === "stale") {
      summary.stale += 1;
    }
    if (problem.freshness === "running") {
      summary.running += 1;
    }
  }
  return summary;
}

function formatProblemsStatusItem(
  summary: StatusProblemSummary,
  labels: StatusBarModelLabels,
  onOpenProblems: () => void,
): StatusBarItem {
  if (summary.errors > 0) {
    return {
      id: "problems",
      label: summary.warnings > 0
        ? labels.problems.errorsAndWarnings(summary.errors, summary.warnings)
        : labels.problems.errors(summary.errors),
      title: labels.openProblems,
      icon: "problems",
      priority: "primary",
      tone: "danger",
      onClick: onOpenProblems,
    };
  }
  if (summary.warnings > 0) {
    return {
      id: "problems",
      label: labels.problems.warnings(summary.warnings),
      title: labels.openProblems,
      icon: "problems",
      priority: "primary",
      tone: "warning",
      onClick: onOpenProblems,
    };
  }
  if (summary.running > 0) {
    return {
      id: "problems",
      label: labels.problems.running,
      title: labels.openProblems,
      icon: "problems",
      priority: "primary",
      tone: "running",
      onClick: onOpenProblems,
    };
  }
  if (summary.stale > 0) {
    return {
      id: "problems",
      label: labels.problems.stale(summary.stale),
      title: labels.openProblems,
      icon: "problems",
      priority: "primary",
      tone: "warning",
      onClick: onOpenProblems,
    };
  }
  return {
    id: "problems",
    label: labels.problems.clear,
    title: labels.openProblems,
    icon: "problems",
    priority: "primary",
    tone: "success",
    onClick: onOpenProblems,
  };
}

function formatProjectIndexStatusItem(
  status: ProjectIndexStatus,
  labels: StatusBarModelLabels,
): StatusBarItem | null {
  if (status.state === "empty") {
    return null;
  }
  if (status.state === "building") {
    return {
      id: "index",
      label: labels.projectIndex.building,
      title: labels.projectIndex.buildingTitle,
      icon: "index",
      priority: "optional",
      tone: "running",
    };
  }
  if (status.state.startsWith("failed:")) {
    return {
      id: "index",
      label: labels.projectIndex.failed,
      title: status.state,
      icon: "index",
      priority: "primary",
      tone: "danger",
    };
  }
  if (status.truncated) {
    return {
      id: "index",
      label: labels.projectIndex.truncated,
      title: labels.projectIndex.title(status.remlFileCount, status.dependencyCount),
      icon: "index",
      priority: "primary",
      tone: "warning",
    };
  }
  return {
    id: "index",
    label: labels.projectIndex.ready(status.symbolCount),
    title: labels.projectIndex.title(status.remlFileCount, status.dependencyCount),
    icon: "index",
    priority: "optional",
  };
}

function formatExecutionTaskStatusItem(
  tasks: StatusExecutionTasks,
  labels: StatusBarModelLabels,
  onOpenTask: (channel: TaskChannelKey) => void,
): StatusBarItem | null {
  const entries = [
    { key: "check" as const, label: labels.tasks.check, task: tasks.check },
    { key: "build" as const, label: labels.tasks.build, task: tasks.build },
    { key: "run" as const, label: labels.tasks.run, task: tasks.run },
  ];
  const running = entries.find((entry) => entry.task.phase === "running");
  if (running) {
    return {
      id: "task",
      label: `${running.label} ${labels.taskPhase.running}`,
      title: running.task.targetPath ?? running.task.summary,
      icon: "task",
      priority: "primary",
      tone: "running",
      onClick: () => onOpenTask(running.key),
    };
  }

  const latest = entries
    .filter((entry) => entry.task.finishedAt)
    .sort((left, right) => (right.task.finishedAt ?? "").localeCompare(left.task.finishedAt ?? ""))[0];
  if (!latest || latest.task.phase === "idle") {
    return null;
  }
  const duration = latest.task.durationMs == null ? "" : ` ${formatDuration(latest.task.durationMs)}`;
  return {
    id: "task",
    label: `${latest.label} ${labels.taskPhase[latest.task.phase as Exclude<TaskState["phase"], "idle">]}${duration}`,
    title: latest.task.summary,
    icon: "task",
    priority: "secondary",
    tone: latest.task.phase === "failed" ? "danger" : "success",
    onClick: () => onOpenTask(latest.key),
  };
}

function formatLspStatusLabel(
  lspStatus: string,
  backendLabel: string,
  labels: StatusBarModelLabels,
) {
  if (backendLabel.includes("error")) {
    return labels.lsp.backendError;
  }
  if (lspStatus.includes("失敗")) {
    return labels.lsp.error;
  }
  if (lspStatus.includes("起動中")) {
    return labels.lsp.ready;
  }
  if (lspStatus.includes("未起動") || lspStatus.includes("停止") || lspStatus.includes("無効")) {
    return labels.lsp.inactive;
  }
  return labels.lsp.ready;
}

function toneForLspStatus(lspStatus: string, backendLabel: string): StatusBarItem["tone"] {
  if (backendLabel.includes("error") || lspStatus.includes("失敗")) {
    return "danger";
  }
  if (lspStatus.includes("未起動") || lspStatus.includes("停止") || lspStatus.includes("無効")) {
    return "warning";
  }
  if (lspStatus.includes("起動中")) {
    return "success";
  }
  return "neutral";
}

function languageLabel(languageId: string) {
  switch (languageId) {
    case REML_LANGUAGE_ID:
      return "Reml";
    case "plaintext":
      return "Plain Text";
    case "json":
      return "JSON";
    case "markdown":
      return "Markdown";
    case "typescript":
      return "TypeScript";
    case "javascript":
      return "JavaScript";
    default:
      return languageId
        .split(/[-_]/)
        .filter(Boolean)
        .map((part) => part.slice(0, 1).toUpperCase() + part.slice(1))
        .join(" ");
  }
}

function basename(path: string) {
  const normalized = path.replace(/[/\\]+$/, "");
  const parts = normalized.split(/[/\\]/);
  return parts[parts.length - 1] || normalized;
}

function formatDuration(durationMs: number) {
  if (durationMs < 1000) {
    return `${durationMs}ms`;
  }
  return `${(durationMs / 1000).toFixed(1)}s`;
}
