import { FolderOpen, History } from "lucide-react";

export type WorkspaceHealthStatus = "ok" | "warning" | "error" | "pending";
export type WorkspaceHealthActionId =
  | "openWorkspace"
  | "openSettings"
  | "openProject"
  | "openRunConfig"
  | "openDebug"
  | "openSourceControl";

export type WorkspaceHealthItem = {
  id: string;
  label: string;
  status: WorkspaceHealthStatus;
  detail: string;
  actionId?: WorkspaceHealthActionId;
  actionLabel?: string;
};

export type WorkspaceWelcomeLabels = {
  title: string;
  subtitle: string;
  openWorkspace: string;
  openLastWorkspace: string;
  recent: string;
  noRecent: string;
  health: string;
  healthStatus: Record<WorkspaceHealthStatus, string>;
};

type WorkspaceWelcomeProps = {
  sessionWorkspaceRoot: string | null;
  recentPaths: string[];
  healthItems: WorkspaceHealthItem[];
  labels: WorkspaceWelcomeLabels;
  onSelectWorkspace: () => void | Promise<void>;
  onOpenWorkspace: (path: string) => void | Promise<void>;
  onHealthAction: (actionId: WorkspaceHealthActionId) => void | Promise<void>;
};

export function WorkspaceWelcome({
  sessionWorkspaceRoot,
  recentPaths,
  healthItems,
  labels,
  onSelectWorkspace,
  onOpenWorkspace,
  onHealthAction,
}: WorkspaceWelcomeProps) {
  const recentCandidates = recentWorkspaceCandidates(sessionWorkspaceRoot, recentPaths);

  return (
    <div className="workspace-welcome">
      <section className="workspace-welcome__hero" aria-label={labels.title}>
        <h1>{labels.title}</h1>
        <p>{labels.subtitle}</p>
        <div className="workspace-welcome__actions">
          <button type="button" onClick={() => void onSelectWorkspace()}>
            <FolderOpen size={16} strokeWidth={2} aria-hidden="true" />
            <span>{labels.openWorkspace}</span>
          </button>
          {sessionWorkspaceRoot ? (
            <button type="button" onClick={() => void onOpenWorkspace(sessionWorkspaceRoot)}>
              <History size={16} strokeWidth={2} aria-hidden="true" />
              <span>{labels.openLastWorkspace}</span>
            </button>
          ) : null}
        </div>
      </section>
      <section className="workspace-welcome__section">
        <div className="workspace-welcome__section-heading">
          <h2>{labels.recent}</h2>
        </div>
        {recentCandidates.length > 0 ? (
          <ul className="workspace-welcome__recent-list">
            {recentCandidates.map((path) => (
              <li key={path}>
                <button type="button" onClick={() => void onOpenWorkspace(path)}>
                  <strong>{basename(path)}</strong>
                  <span>{path}</span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="workspace-welcome__empty">{labels.noRecent}</p>
        )}
      </section>
      <section className="workspace-welcome__section workspace-welcome__health">
        <div className="workspace-welcome__section-heading">
          <h2>{labels.health}</h2>
        </div>
        {healthItems.map((item) => (
          <div className="workspace-welcome__health-row" key={item.id}>
            <span
              className={`workspace-welcome__health-state workspace-welcome__health-state--${item.status}`}
              title={labels.healthStatus[item.status]}
            />
            <span>{item.label}</span>
            <strong>{item.detail}</strong>
            {item.actionId && item.actionLabel ? (
              <button type="button" onClick={() => void onHealthAction(item.actionId!)}>
                {item.actionLabel}
              </button>
            ) : null}
          </div>
        ))}
      </section>
    </div>
  );
}

function recentWorkspaceCandidates(sessionWorkspaceRoot: string | null, recentPaths: string[]) {
  const candidates = [sessionWorkspaceRoot, ...recentPaths.map(parentDirectory)]
    .filter((path): path is string => Boolean(path))
    .map((path) => path.replace(/[/\\]+$/, ""));
  return Array.from(new Set(candidates)).slice(0, 5);
}

function parentDirectory(path: string) {
  const normalized = path.replace(/[/\\]+$/, "");
  const separatorIndex = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  if (separatorIndex <= 0) {
    return normalized;
  }
  return normalized.slice(0, separatorIndex);
}

function basename(path: string) {
  const normalized = path.replace(/[/\\]+$/, "");
  return normalized.split(/[\\/]/).filter(Boolean).pop() ?? normalized;
}
