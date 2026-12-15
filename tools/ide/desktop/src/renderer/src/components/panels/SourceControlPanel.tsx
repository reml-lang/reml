import { useEffect, useRef, useState } from "react";
import { Columns2, FileText, FolderSearch, GitCommit, Minus, Plus, RefreshCw, Trash2 } from "lucide-react";
import type {
  DiffHunk,
  GitCommitFileChange,
  GitCommitFilesResult,
  GitGraphCommit,
  GitGraphResult,
  GitStatusEntry,
  GitStatusResult,
} from "@/types";

export type SourceControlDiffMode = "staged" | "unstaged";
export type SourceControlViewMode = "changes" | "graph";

type SourceControlPanelProps = {
  status: GitStatusResult | null;
  statusText: string;
  selectedPath: string | null;
  diffMode: SourceControlDiffMode;
  diffText: string;
  diffNotice: string | null;
  hunks: DiffHunk[];
  commitMessage: string;
  commitStatus: string;
  onRefresh: () => void | Promise<void>;
  onSelectEntry: (entry: GitStatusEntry, mode?: SourceControlDiffMode) => void | Promise<void>;
  onDiffModeChange: (mode: SourceControlDiffMode) => void | Promise<void>;
  onStage: (path: string) => void | Promise<void>;
  onStageAll: () => void | Promise<void>;
  onUnstage: (path: string) => void | Promise<void>;
  onUnstageAll: () => void | Promise<void>;
  onDiscard: (entry: GitStatusEntry) => void | Promise<void>;
  onOpenFile: (entry: GitStatusEntry) => void | Promise<void>;
  onRevealFile: (entry: GitStatusEntry) => void | Promise<void>;
  onOpenDiff: (entry: GitStatusEntry, mode?: SourceControlDiffMode) => void | Promise<void>;
  onStageHunk: (hunk: DiffHunk) => void | Promise<void>;
  onUnstageHunk: (hunk: DiffHunk) => void | Promise<void>;
  onRevertHunk: (hunk: DiffHunk) => void | Promise<void>;
  onCommitMessageChange: (value: string) => void;
  onCommit: () => void | Promise<void>;
  labels: SourceControlPanelLabels;
  disabled?: boolean;
  variant?: "bottom" | "sidebar";
  showSidebarHeader?: boolean;
  viewMode?: SourceControlViewMode;
  onViewModeChange?: (mode: SourceControlViewMode) => void;
  graphStatus?: "idle" | "loading" | "ready" | "error";
  graph?: GitGraphResult | null;
  graphError?: string | null;
  selectedGraphCommitHash?: string | null;
  graphBranchFilter?: string;
  graphSearchQuery?: string;
  graphBranchOptions?: Array<{ value: string; label: string }>;
  graphCommitFilesStatus?: "idle" | "loading" | "ready" | "error";
  graphCommitFiles?: GitCommitFilesResult | null;
  graphCommitFilesError?: string | null;
  onSelectGraphCommit?: (hash: string | null) => void;
  onGraphRefresh?: () => void | Promise<void>;
  onGraphLoadMore?: () => void | Promise<void>;
  onGraphBranchFilterChange?: (value: string) => void;
  onGraphSearchQueryChange?: (value: string) => void;
  onOpenGraphCommitFileDiff?: (commitHash: string, path: string) => void | Promise<void>;
};

export type SourceControlPanelLabels = {
  title: string;
  refresh: string;
  commitMessage: string;
  commit: string;
  cancel: string;
  actionForPath: (action: string, path: string) => string;
  notRepositoryTitle: string;
  notRepositoryDetail: string;
  disabledTitle: string;
  disabledDetail: string;
  cleanTitle: string;
  cleanDetail: string;
  viewMode: string;
  changesView: string;
  graphView: string;
  graphLoading: string;
  graphEmptyTitle: string;
  graphEmptyDetail: string;
  graphLoaded: (count: number) => string;
  graphTruncated: (maxCount: number) => string;
  graphErrorTitle: string;
  graphCommitAria: (commit: {
    subject: string;
    shortHash: string;
    authorName: string;
    refs: string;
    isMerge: boolean;
  }) => string;
  graphMerge: string;
  graphHead: string;
  graphDetails: string;
  graphRefresh: string;
  graphBranchFilter: string;
  graphAllBranches: string;
  graphSearch: string;
  graphLoadMore: string;
  graphParents: string;
  graphChangedFiles: string;
  graphFilesLoading: string;
  graphFilesLoadFailed: string;
  graphNoChangedFiles: string;
  graphCopyHash: string;
  graphOpenFileDiff: string;
  graphFileStatus: Record<GitCommitFileChange["status"], string>;
  graphUnavailableTitle: string;
  graphUnavailableDetail: string;
  selectChangedFile: string;
  stage: string;
  stageAll: string;
  unstage: string;
  unstageAll: string;
  discardFile: string;
  openFile: string;
  revealFile: string;
  openDiff: string;
  diff: string;
  stagedDiff: string;
  unstagedDiff: string;
  deletedDiff: string;
  renamedDiff: string;
  diffForPath: (path: string) => string;
  noDiff: string;
  conflictCommitBlocked: (count: number) => string;
  conflictResolveHint: string;
  loadingDiff: string;
  diffLoadFailed: (message: string) => string;
  stagePathStatus: (path: string) => string;
  stageFailed: string;
  stageAllStatus: string;
  stageAllFailed: string;
  unstagePathStatus: (path: string) => string;
  unstageFailed: string;
  unstageAllStatus: string;
  unstageAllFailed: string;
  discardDialogTitle: string;
  discardDialogDetail: (path: string, untracked: boolean) => string;
  discardConfirm: string;
  discardPathStatus: (path: string) => string;
  discardFailed: string;
  revealFileFailed: string;
  openDiffEditorFailed: string;
  revertHunkDialogTitle: string;
  revertHunkConfirm: string;
  stageHunkStatus: (header: string) => string;
  stageHunkFailed: string;
  unstageHunkStatus: (header: string) => string;
  unstageHunkFailed: string;
  revertHunkStatus: (header: string) => string;
  revertHunkFailed: string;
  commitDialogTitle: string;
  commitDialogDetail: (message: string) => string;
  commitConfirm: string;
  commitCompleted: string;
  commitFailed: string;
  stageHunk: string;
  unstageHunk: string;
  revertHunk: string;
  changes: (count: number) => string;
  stagedChanges: string;
  unstagedChanges: string;
  untrackedChanges: string;
  mergeConflicts: string;
  sectionCount: (count: number) => string;
  staged: (count: number) => string;
  unstaged: (count: number) => string;
  untracked: (count: number) => string;
  conflicts: (count: number) => string;
};

export function SourceControlPanel({
  status,
  statusText,
  selectedPath,
  diffMode,
  diffText,
  diffNotice,
  hunks,
  commitMessage,
  commitStatus,
  onRefresh,
  onSelectEntry,
  onDiffModeChange,
  onStage,
  onStageAll,
  onUnstage,
  onUnstageAll,
  onDiscard,
  onOpenFile,
  onRevealFile,
  onOpenDiff,
  onStageHunk,
  onUnstageHunk,
  onRevertHunk,
  onCommitMessageChange,
  onCommit,
  labels,
  disabled = false,
  variant = "bottom",
  showSidebarHeader = true,
  viewMode = "changes",
  onViewModeChange,
  graphStatus = "idle",
  graph = null,
  graphError = null,
  selectedGraphCommitHash = null,
  graphBranchFilter = "",
  graphSearchQuery = "",
  graphBranchOptions = [],
  graphCommitFilesStatus = "idle",
  graphCommitFiles = null,
  graphCommitFilesError = null,
  onSelectGraphCommit,
  onGraphRefresh,
  onGraphLoadMore,
  onGraphBranchFilterChange,
  onGraphSearchQueryChange,
  onOpenGraphCommitFileDiff,
}: SourceControlPanelProps) {
  const entries = status?.entries ?? [];
  const stagedCount = status?.counts?.staged ?? entries.filter((entry) => entry.staged).length;
  const unstagedCount = status?.counts?.unstaged ?? entries.filter((entry) => entry.unstaged).length;
  const untrackedCount = status?.counts?.untracked ?? entries.filter((entry) => entry.untracked).length;
  const conflictCount = status?.counts?.conflicted ?? entries.filter((entry) => entry.conflicted).length;
  const sections = buildSourceControlSections(entries, labels);
  const selectedEntry = entries.find((entry) => entry.path === selectedPath) ?? null;
  const selectedConflict = selectedEntry?.conflicted ?? false;
  const isSidebar = variant === "sidebar";
  const viewTabs = (
    <div className="source-control-panel__view-tabs" role="tablist" aria-label={labels.viewMode}>
      <button
        type="button"
        role="tab"
        aria-selected={viewMode === "changes"}
        onClick={() => onViewModeChange?.("changes")}
      >
        {labels.changesView}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={viewMode === "graph"}
        onClick={() => onViewModeChange?.("graph")}
      >
        {labels.graphView}
      </button>
    </div>
  );
  const graphContent = (
    <section className="source-control-panel__graph-skeleton" aria-label={labels.graphView}>
      {graphStatus === "loading" && !graph ? (
        <div className="empty-panel-state">
          <strong>{labels.graphLoading}</strong>
        </div>
      ) : graphStatus === "error" ? (
        <div className="empty-panel-state">
          <strong>{labels.graphErrorTitle}</strong>
          <p>{graphError}</p>
        </div>
      ) : status && !status.isRepository ? (
        <div className="empty-panel-state">
          <strong>{labels.graphUnavailableTitle}</strong>
          <p>{labels.graphUnavailableDetail}</p>
        </div>
      ) : graph && graph.commits.length > 0 ? (
        <div className="source-control-panel__graph-summary">
          <GitGraphToolbar
            branchFilter={graphBranchFilter}
            searchQuery={graphSearchQuery}
            branchOptions={graphBranchOptions}
            onRefresh={onGraphRefresh}
            onBranchFilterChange={onGraphBranchFilterChange}
            onSearchQueryChange={onGraphSearchQueryChange}
            labels={labels}
          />
          <GitGraphView
            commits={graph.commits}
            searchQuery={graphSearchQuery}
            selectedHash={selectedGraphCommitHash}
            hasMore={graph.truncated}
            loadingMore={graphStatus === "loading"}
            filesStatus={graphCommitFilesStatus}
            commitFiles={graphCommitFiles}
            filesError={graphCommitFilesError}
            onSelectCommit={onSelectGraphCommit}
            onOpenFileDiff={onOpenGraphCommitFileDiff}
            onReachEnd={onGraphLoadMore}
            labels={labels}
          />
        </div>
      ) : (
        <div className="empty-panel-state">
          <strong>{labels.graphEmptyTitle}</strong>
          <p>{labels.graphEmptyDetail}</p>
        </div>
      )}
    </section>
  );
  const renderEntryRow = (entry: GitStatusEntry, actions: SourceControlSection["actions"]) => (
    <div
      key={`${actions}-${entry.path}-${entry.indexStatus}-${entry.worktreeStatus}`}
      className={`source-control-panel__row${
        selectedPath === entry.path ? " source-control-panel__row--active" : ""
      }`}
    >
      <button
        type="button"
        className="source-control-panel__entry"
        onClick={() => void onSelectEntry(entry, diffModeForSection(actions))}
      >
        <span
          className={`source-control-panel__status source-control-panel__status--${statusClass(entry)}`}
        >
          {statusLabel(entry)}
        </span>
        <span className="source-control-panel__path">
          <code>{entry.path}</code>
          {entry.originalPath ? <small>{entry.originalPath}</small> : null}
        </span>
      </button>
      <div className="source-control-panel__actions">
        {actions !== "staged" ? (
          <button
            type="button"
            title={labels.stage}
            aria-label={labels.actionForPath(labels.stage, entry.path)}
            onClick={() => void onStage(entry.path)}
          >
            <Plus size={13} strokeWidth={2} />
          </button>
        ) : null}
        {actions !== "unstaged" && !entry.untracked ? (
          <button
            type="button"
            title={labels.unstage}
            aria-label={labels.actionForPath(labels.unstage, entry.path)}
            onClick={() => void onUnstage(entry.path)}
          >
            <Minus size={13} strokeWidth={2} />
          </button>
        ) : null}
        <button
          type="button"
          title={labels.openDiff}
          aria-label={labels.actionForPath(labels.openDiff, entry.path)}
          onClick={() => void onOpenDiff(entry, diffModeForSection(actions))}
        >
          <Columns2 size={13} strokeWidth={2} />
        </button>
        {!entry.deleted ? (
          <button
            type="button"
            title={labels.openFile}
            aria-label={labels.actionForPath(labels.openFile, entry.path)}
            onClick={() => void onOpenFile(entry)}
          >
            <FileText size={13} strokeWidth={2} />
          </button>
        ) : null}
        <button
          type="button"
          title={labels.revealFile}
          aria-label={labels.actionForPath(labels.revealFile, entry.path)}
          onClick={() => void onRevealFile(entry)}
        >
          <FolderSearch size={13} strokeWidth={2} />
        </button>
        <button
          type="button"
          title={labels.discardFile}
          aria-label={labels.actionForPath(labels.discardFile, entry.path)}
          onClick={() => void onDiscard(entry)}
        >
          <Trash2 size={13} strokeWidth={2} />
        </button>
      </div>
    </div>
  );
  const content = (
    <div
      className={`source-control-panel${
        isSidebar ? " source-control-panel--sidebar" : ""
      }`}
    >
      {isSidebar && showSidebarHeader ? (
        <div className="source-control-panel__sidebar-header">
          <div>
            <h2>{labels.title}</h2>
            <p>{statusText}</p>
          </div>
          <button
            type="button"
            className="icon-button"
            title={labels.refresh}
            aria-label={labels.refresh}
            onClick={() => void onRefresh()}
          >
            <RefreshCw size={14} strokeWidth={2} />
          </button>
        </div>
      ) : null}
      {viewTabs}
      {disabled ? (
        <div className="empty-panel-state">
          <strong>{labels.disabledTitle}</strong>
          <p>{labels.disabledDetail}</p>
        </div>
      ) : viewMode === "graph" ? (
        graphContent
      ) : (
        <>
      <div className="source-control-panel__commit">
        <input
          value={commitMessage}
          onChange={(event) => onCommitMessageChange(event.currentTarget.value)}
          placeholder={labels.commitMessage}
          aria-label={labels.commitMessage}
        />
        <button
          type="button"
          onClick={() => void onCommit()}
          disabled={!commitMessage.trim() || stagedCount === 0 || conflictCount > 0}
          title={conflictCount > 0 ? labels.conflictCommitBlocked(conflictCount) : labels.commit}
        >
          <GitCommit size={14} strokeWidth={2} />
          <span>{labels.commit}</span>
        </button>
        <span>{commitStatus}</span>
      </div>
      {conflictCount > 0 ? (
        <p className="source-control-panel__conflict-warning">{labels.conflictCommitBlocked(conflictCount)}</p>
      ) : null}
      {status && !status.isRepository ? (
        <div className="empty-panel-state">
          <strong>{labels.notRepositoryTitle}</strong>
          <p>{labels.notRepositoryDetail}</p>
        </div>
      ) : entries.length > 0 ? (
        <div className="source-control-panel__list">
          {sections.map((section) => section.entries.length > 0 ? (
            <details
              key={section.id}
              className={`source-control-panel__section source-control-panel__section--${section.id}`}
              open
            >
              <summary>
                <span>{section.title}</span>
                <span className="source-control-panel__section-actions">
                  <span>{labels.sectionCount(section.entries.length)}</span>
                  {section.actions === "staged" ? (
                    <button type="button" aria-label={labels.unstageAll} onClick={(event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      void onUnstageAll();
                    }}>
                      {labels.unstageAll}
                    </button>
                  ) : section.actions === "unstaged" || section.actions === "untracked" ? (
                    <button type="button" aria-label={labels.stageAll} onClick={(event) => {
                      event.preventDefault();
                      event.stopPropagation();
                      void onStageAll();
                    }}>
                      {labels.stageAll}
                    </button>
                  ) : null}
                </span>
              </summary>
              <div className="source-control-panel__section-list">
                {section.entries.map((entry) => renderEntryRow(entry, section.actions))}
              </div>
            </details>
          ) : null)}
        </div>
      ) : (
        <div className="empty-panel-state">
          <strong>{labels.cleanTitle}</strong>
          <p>{labels.cleanDetail}</p>
        </div>
      )}
      {isSidebar ? (
        <section className="source-control-panel__sidebar-diff">
          <div className="source-control-panel__sidebar-diff-header">
            <strong>{selectedPath ? selectedPath : labels.selectChangedFile}</strong>
            <div className="source-control-panel__diff-tabs" role="tablist" aria-label={labels.diff}>
              <button
                type="button"
                role="tab"
                aria-selected={diffMode === "unstaged"}
                className={diffMode === "unstaged" ? "source-control-panel__diff-tab--active" : ""}
                onClick={() => void onDiffModeChange("unstaged")}
              >
                {labels.unstagedDiff}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={diffMode === "staged"}
                className={diffMode === "staged" ? "source-control-panel__diff-tab--active" : ""}
                onClick={() => void onDiffModeChange("staged")}
              >
                {labels.stagedDiff}
              </button>
            </div>
          </div>
          {selectedConflict ? (
            <p className="source-control-panel__diff-notice source-control-panel__diff-notice--conflict">
              {labels.conflictResolveHint}
            </p>
          ) : hunks.length > 0 ? (
            <div className="source-control-panel__hunks">
              {hunks.map((hunk, index) => (
                <div key={`${hunk.header}-${index}`}>
                  <span>{hunk.header}</span>
                  {diffMode === "staged" ? (
                    <button type="button" onClick={() => void onUnstageHunk(hunk)}>
                      {labels.unstageHunk}
                    </button>
                  ) : (
                    <>
                      <button type="button" onClick={() => void onStageHunk(hunk)}>
                        {labels.stageHunk}
                      </button>
                      <button type="button" onClick={() => void onRevertHunk(hunk)}>
                        {labels.revertHunk}
                      </button>
                    </>
                  )}
                </div>
              ))}
            </div>
          ) : diffNotice ? (
            <p className="source-control-panel__diff-notice">{diffNotice}</p>
          ) : null}
        </section>
      ) : (
        <section className="source-control-panel__diff">
          <header>
            <strong>{selectedPath ? labels.diffForPath(selectedPath) : labels.diff}</strong>
            <div className="source-control-panel__diff-tabs" role="tablist" aria-label={labels.diff}>
              <button
                type="button"
                role="tab"
                aria-selected={diffMode === "unstaged"}
                className={diffMode === "unstaged" ? "source-control-panel__diff-tab--active" : ""}
                onClick={() => void onDiffModeChange("unstaged")}
              >
                {labels.unstagedDiff}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={diffMode === "staged"}
                className={diffMode === "staged" ? "source-control-panel__diff-tab--active" : ""}
                onClick={() => void onDiffModeChange("staged")}
              >
                {labels.stagedDiff}
              </button>
            </div>
          </header>
          {selectedConflict ? (
            <p className="source-control-panel__diff-notice source-control-panel__diff-notice--conflict">
              {labels.conflictResolveHint}
            </p>
          ) : hunks.length > 0 ? (
            <div className="source-control-panel__hunks">
              {hunks.map((hunk, index) => (
                <div key={`${hunk.header}-${index}`}>
                  <span>{hunk.header}</span>
                  {diffMode === "staged" ? (
                    <button type="button" onClick={() => void onUnstageHunk(hunk)}>
                      {labels.unstageHunk}
                    </button>
                  ) : (
                    <>
                      <button type="button" onClick={() => void onStageHunk(hunk)}>
                        {labels.stageHunk}
                      </button>
                      <button type="button" onClick={() => void onRevertHunk(hunk)}>
                        {labels.revertHunk}
                      </button>
                    </>
                  )}
                </div>
              ))}
            </div>
          ) : diffNotice ? (
            <p className="source-control-panel__diff-notice">{diffNotice}</p>
          ) : null}
          <pre>{diffText || labels.noDiff}</pre>
        </section>
      )}
        </>
      )}
    </div>
  );

  return (
    <div className="bottom-content">
      {!isSidebar ? (
        <div className="bottom-content__header">
          <div className="bottom-content__heading">
            <h2>{labels.title}</h2>
            <p>{statusText}</p>
          </div>
          <div className="panel-metrics">
            {status?.branch ? <span className="metric-pill">{status.branch}</span> : null}
            <span className="metric-pill">{labels.staged(stagedCount)}</span>
            <span className="metric-pill">{labels.unstaged(unstagedCount)}</span>
            {untrackedCount > 0 ? <span className="metric-pill">{labels.untracked(untrackedCount)}</span> : null}
            {conflictCount > 0 ? <span className="metric-pill metric-pill--error">{labels.conflicts(conflictCount)}</span> : null}
            <button
              type="button"
              className="icon-button"
              title={labels.refresh}
              aria-label={labels.refresh}
              onClick={() => void onRefresh()}
            >
              <RefreshCw size={14} strokeWidth={2} />
            </button>
          </div>
        </div>
      ) : null}
      <div className="bottom-content__body">{content}</div>
    </div>
  );
}

type SourceControlSection = {
  id: "conflicts" | "staged" | "changes" | "untracked";
  title: string;
  entries: GitStatusEntry[];
  actions: "staged" | "unstaged" | "untracked" | "conflict";
};

type GitGraphLaneCommit = GitGraphCommit & {
  lane: number;
  parentLanes: number[];
  activeLanes: number[];
  isMerge: boolean;
};

type GitGraphViewProps = {
  commits: GitGraphCommit[];
  searchQuery: string;
  selectedHash: string | null;
  hasMore: boolean;
  loadingMore: boolean;
  filesStatus: "idle" | "loading" | "ready" | "error";
  commitFiles: GitCommitFilesResult | null;
  filesError: string | null;
  onSelectCommit?: (hash: string | null) => void;
  onOpenFileDiff?: (commitHash: string, path: string) => void | Promise<void>;
  onReachEnd?: () => void | Promise<void>;
  labels: SourceControlPanelLabels;
};

function GitGraphToolbar({
  branchFilter,
  searchQuery,
  branchOptions,
  onRefresh,
  onBranchFilterChange,
  onSearchQueryChange,
  labels,
}: {
  branchFilter: string;
  searchQuery: string;
  branchOptions: Array<{ value: string; label: string }>;
  onRefresh?: () => void | Promise<void>;
  onBranchFilterChange?: (value: string) => void;
  onSearchQueryChange?: (value: string) => void;
  labels: SourceControlPanelLabels;
}) {
  return (
    <div className="source-control-panel__graph-toolbar">
      <button type="button" onClick={() => void onRefresh?.()}>{labels.graphRefresh}</button>
      <select
        aria-label={labels.graphBranchFilter}
        value={branchFilter}
        onChange={(event) => onBranchFilterChange?.(event.currentTarget.value)}
      >
        <option value="">{labels.graphAllBranches}</option>
        {branchOptions.map((option) => (
          <option key={option.value} value={option.value}>{option.label}</option>
        ))}
      </select>
      <input
        value={searchQuery}
        aria-label={labels.graphSearch}
        placeholder={labels.graphSearch}
        onChange={(event) => onSearchQueryChange?.(event.currentTarget.value)}
      />
    </div>
  );
}

function GitGraphView({
  commits,
  searchQuery,
  selectedHash,
  hasMore,
  loadingMore,
  filesStatus,
  commitFiles,
  filesError,
  onSelectCommit,
  onOpenFileDiff,
  onReachEnd,
  labels,
}: GitGraphViewProps) {
  const normalizedQuery = searchQuery.trim().toLowerCase();
  const filteredCommits = normalizedQuery
    ? commits.filter((commit) => graphCommitMatchesQuery(commit, normalizedQuery))
    : commits;
  const laneCommits = computeGitGraphLanes(filteredCommits);
  const [expandedHash, setExpandedHash] = useState<string | null>(null);
  const loadMoreSentinelRef = useRef<HTMLDivElement | null>(null);
  const activeHash = selectedHash && commits.some((commit) => commit.hash === selectedHash)
    ? selectedHash
    : laneCommits[0]?.hash ?? null;
  useEffect(() => {
    if (expandedHash && !laneCommits.some((commit) => commit.hash === expandedHash)) {
      setExpandedHash(null);
    }
  }, [expandedHash, laneCommits]);
  useEffect(() => {
    const sentinel = loadMoreSentinelRef.current;
    if (!sentinel || !hasMore || loadingMore || normalizedQuery || !onReachEnd) {
      return;
    }
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) {
        void onReachEnd();
      }
    }, { root: null, rootMargin: "160px 0px", threshold: 0 });
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, [hasMore, loadingMore, normalizedQuery, onReachEnd]);
  const laneCount = Math.max(1, ...laneCommits.flatMap((commit) => [
    commit.lane,
    ...commit.parentLanes,
    ...commit.activeLanes,
  ])) + 1;
  const graphWidth = Math.max(32, laneCount * 14 + 10);
  const selectByOffset = (offset: number) => {
    if (!onSelectCommit || laneCommits.length === 0) {
      return;
    }
    const index = Math.max(0, laneCommits.findIndex((commit) => commit.hash === activeHash));
    const next = laneCommits[Math.min(laneCommits.length - 1, Math.max(0, index + offset))];
    if (next) {
      onSelectCommit(next.hash);
    }
  };

  return (
    <div
      className="source-control-panel__graph-list"
      role="listbox"
      aria-label={labels.graphView}
      onKeyDown={(event) => {
        if (event.key === "ArrowDown") {
          event.preventDefault();
          selectByOffset(1);
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          selectByOffset(-1);
        } else if (event.key === "Enter" && activeHash) {
          event.preventDefault();
          setExpandedHash((current) => current === activeHash ? null : activeHash);
          onSelectCommit?.(activeHash);
        }
      }}
    >
      {laneCommits.map((commit, index) => {
        const refsText = commit.refs.map((reference) => reference.name).join(", ");
        const selected = commit.hash === activeHash;
        const expanded = selected && expandedHash === commit.hash;
        const displayRefs = commit.refs.filter((reference) => reference.name !== "HEAD");
        const rowRefs = displayRefs.slice(0, 1);
        const hiddenRefCount = Math.max(0, displayRefs.length - rowRefs.length);
        return (
          <div key={commit.hash} className="source-control-panel__graph-row-group" role="presentation">
            <button
              type="button"
              className={`source-control-panel__graph-row${
                selected ? " source-control-panel__graph-row--active" : ""
              }`}
              role="option"
              aria-selected={selected}
              aria-label={labels.graphCommitAria({
                subject: commit.subject,
                shortHash: commit.shortHash,
                authorName: commit.authorName,
                refs: refsText,
                isMerge: commit.isMerge,
              })}
              onClick={() => {
                setExpandedHash((current) => current === commit.hash ? null : commit.hash);
                onSelectCommit?.(commit.hash);
              }}
            >
              <GitGraphCell
                commit={commit}
                width={graphWidth}
                isFirst={index === 0}
                isLast={index === laneCommits.length - 1}
                expanded={expanded}
              />
              <span className="source-control-panel__graph-row-summary">
                {commit.isHead ? <span className="source-control-panel__graph-head">{labels.graphHead}</span> : null}
                {commit.isMerge ? <span className="source-control-panel__graph-merge">{labels.graphMerge}</span> : null}
                {rowRefs.map((reference) => (
                  <span
                    key={`${commit.hash}-${reference.fullName}`}
                    className={`source-control-panel__graph-ref source-control-panel__graph-ref--${reference.kind}`}
                  >
                    {reference.name}
                  </span>
                ))}
                {hiddenRefCount > 0 ? (
                  <span className="source-control-panel__graph-ref source-control-panel__graph-ref--more">
                    +{hiddenRefCount}
                  </span>
                ) : null}
                <strong>{commit.subject}</strong>
              </span>
              <span className="source-control-panel__graph-detail">
                <code>{commit.shortHash}</code>
              </span>
            </button>
            {expanded ? (
              <GitGraphInlineFiles
                commit={commit}
                graphWidth={graphWidth}
                filesStatus={filesStatus}
                commitFiles={commitFiles?.commitHash === commit.hash ? commitFiles : null}
                filesError={filesError}
                onOpenFileDiff={onOpenFileDiff}
                labels={labels}
              />
            ) : null}
          </div>
        );
      })}
      {hasMore && !normalizedQuery ? (
        <div
          ref={loadMoreSentinelRef}
          className="source-control-panel__graph-load-sentinel"
          aria-hidden="true"
        />
      ) : null}
    </div>
  );
}

function graphCommitMatchesQuery(commit: GitGraphCommit, query: string) {
  return [
    commit.hash,
    commit.shortHash,
    commit.subject,
    commit.authorName,
    commit.authorEmail,
    ...commit.refs.flatMap((reference) => [reference.name, reference.fullName]),
  ].some((value) => value.toLowerCase().includes(query));
}

function GitGraphCell({
  commit,
  width,
  isFirst,
  isLast,
  expanded,
}: {
  commit: GitGraphLaneCommit;
  width: number;
  isFirst: boolean;
  isLast: boolean;
  expanded: boolean;
}) {
  const xForLane = (lane: number) => lane * 14 + 8;
  const laneClass = (lane: number) => `source-control-panel__graph-edge--lane-${lane % 6}`;
  const yTop = 0;
  const yMid = 14;
  const yBottom = 28;
  const curveControlY = 21;
  const hasParents = commit.parents.length > 0;
  const verticalPath = (lane: number) => {
    const x = xForLane(lane);
    const yStart = isFirst ? yMid : yTop;
    const yEnd = (isLast && !expanded) || (!hasParents && lane === commit.lane) ? yMid : yBottom;
    return `M${x} ${yStart} L${x} ${yEnd}`;
  };
  return (
    <svg
      className="source-control-panel__graph-cell"
      width={width}
      height={28}
      viewBox={`0 0 ${width} 28`}
      aria-hidden="true"
      focusable="false"
    >
      {commit.activeLanes.map((lane) => (
        <path
          key={`active-${commit.hash}-${lane}`}
          d={verticalPath(lane)}
          className={`source-control-panel__graph-edge ${laneClass(lane)}`}
        />
      ))}
      {(!isLast || expanded) ? commit.parentLanes.map((parentLane) => (
        <path
          key={`parent-${commit.hash}-${parentLane}`}
          d={`M${xForLane(commit.lane)} ${yMid} C${xForLane(commit.lane)} ${curveControlY} ${xForLane(parentLane)} ${curveControlY} ${xForLane(parentLane)} ${yBottom}`}
          className={`source-control-panel__graph-edge ${laneClass(parentLane)}`}
        />
      )) : null}
      <circle
        cx={xForLane(commit.lane)}
        cy={yMid}
        r={commit.isHead ? 4.4 : 3.6}
        className={`source-control-panel__graph-node${
          commit.isMerge ? " source-control-panel__graph-node--merge" : ""
        }${commit.isHead ? " source-control-panel__graph-node--head" : ""}`}
      />
    </svg>
  );
}

function GitGraphLaneExtension({ commit, width }: { commit: GitGraphLaneCommit; width: number }) {
  const xForLane = (lane: number) => lane * 14 + 8;
  const laneClass = (lane: number) => `source-control-panel__graph-edge--lane-${lane % 6}`;
  const lanes = Array.from(new Set([...commit.activeLanes, ...commit.parentLanes]));
  return (
    <svg
      className="source-control-panel__graph-cell source-control-panel__graph-cell--extension"
      width={width}
      height="100%"
      viewBox={`0 0 ${width} 24`}
      preserveAspectRatio="none"
      aria-hidden="true"
      focusable="false"
    >
      {lanes.map((lane) => (
        <path
          key={`inline-active-${commit.hash}-${lane}`}
          d={`M${xForLane(lane)} 0 L${xForLane(lane)} 24`}
          className={`source-control-panel__graph-edge ${laneClass(lane)}`}
        />
      ))}
    </svg>
  );
}

function GitGraphInlineFiles({
  commit,
  graphWidth,
  filesStatus,
  commitFiles,
  filesError,
  onOpenFileDiff,
  labels,
}: {
  commit: GitGraphLaneCommit;
  graphWidth: number;
  filesStatus: "idle" | "loading" | "ready" | "error";
  commitFiles: GitCommitFilesResult | null;
  filesError: string | null;
  onOpenFileDiff?: (commitHash: string, path: string) => void | Promise<void>;
  labels: SourceControlPanelLabels;
}) {
  return (
    <div className="source-control-panel__graph-inline-files">
      <GitGraphLaneExtension commit={commit} width={graphWidth} />
      <GitGraphFilesList
        commit={commit}
        filesStatus={filesStatus}
        commitFiles={commitFiles}
        filesError={filesError}
        onOpenFileDiff={onOpenFileDiff}
        labels={labels}
        variant="inline"
      />
    </div>
  );
}

function GitGraphFilesList({
  commit,
  filesStatus,
  commitFiles,
  filesError,
  onOpenFileDiff,
  labels,
  variant = "details",
}: {
  commit: GitGraphCommit;
  filesStatus: "idle" | "loading" | "ready" | "error";
  commitFiles: GitCommitFilesResult | null;
  filesError: string | null;
  onOpenFileDiff?: (commitHash: string, path: string) => void | Promise<void>;
  labels: SourceControlPanelLabels;
  variant?: "details" | "inline";
}) {
  const className = variant === "inline"
    ? "source-control-panel__graph-files source-control-panel__graph-files--inline"
    : "source-control-panel__graph-files";
  if (filesStatus === "loading" || !commitFiles) {
    return <p className="source-control-panel__graph-files-state">{labels.graphFilesLoading}</p>;
  }
  if (filesStatus === "error") {
    return <p className="source-control-panel__graph-files-state">{`${labels.graphFilesLoadFailed}: ${filesError ?? ""}`}</p>;
  }
  if (commitFiles && commitFiles.files.length > 0) {
    return (
      <div className={className}>
        {commitFiles.files.map((file) => (
          <button
            key={`${commit.hash}-${file.path}-${file.originalPath ?? ""}`}
            type="button"
            onClick={() => void onOpenFileDiff?.(commit.hash, file.path)}
            title={labels.graphOpenFileDiff}
          >
            <span className={`source-control-panel__graph-file-status source-control-panel__graph-file-status--${file.status}`}>
              {statusShortLabel(file.status)}
            </span>
            <span>
              <code>{file.path}</code>
              {file.originalPath ? <small>{file.originalPath}</small> : null}
            </span>
            <span>{labels.graphFileStatus[file.status]}</span>
          </button>
        ))}
      </div>
    );
  }
  return <p className="source-control-panel__graph-files-state">{labels.graphNoChangedFiles}</p>;
}

function statusShortLabel(status: GitCommitFileChange["status"]) {
  switch (status) {
    case "added":
      return "A";
    case "deleted":
      return "D";
    case "renamed":
      return "R";
    case "copied":
      return "C";
    case "typechange":
      return "T";
    case "unknown":
      return "?";
    default:
      return "M";
  }
}

function computeGitGraphLanes(commits: GitGraphCommit[]): GitGraphLaneCommit[] {
  const lanes: Array<string | null> = [];
  const rows: GitGraphLaneCommit[] = [];
  for (const commit of commits) {
    let lane = lanes.indexOf(commit.hash);
    if (lane < 0) {
      lane = lanes.findIndex((value) => value === null);
      if (lane < 0) {
        lane = lanes.length;
        lanes.push(commit.hash);
      } else {
        lanes[lane] = commit.hash;
      }
    }
    const activeLanes = lanes.flatMap((hash, index) => hash ? [index] : []);
    const parentLanes: number[] = [];
    commit.parents.forEach((parent, index) => {
      const existingLane = lanes.indexOf(parent);
      if (existingLane >= 0) {
        parentLanes.push(existingLane);
        return;
      }
      if (index === 0) {
        lanes[lane] = parent;
        parentLanes.push(lane);
        return;
      }
      lanes.push(parent);
      parentLanes.push(lanes.length - 1);
    });
    if (commit.parents.length === 0) {
      lanes[lane] = null;
    } else if (parentLanes[0] !== lane) {
      lanes[lane] = null;
    }
    while (lanes.length > 0 && lanes[lanes.length - 1] === null) {
      lanes.pop();
    }
    rows.push({
      ...commit,
      lane,
      parentLanes,
      activeLanes,
      isMerge: commit.parents.length > 1,
    });
  }
  return rows;
}

function buildSourceControlSections(
  entries: GitStatusEntry[],
  labels: SourceControlPanelLabels,
): SourceControlSection[] {
  return [
    {
      id: "conflicts",
      title: labels.mergeConflicts,
      entries: entries.filter((entry) => entry.conflicted),
      actions: "conflict",
    },
    {
      id: "staged",
      title: labels.stagedChanges,
      entries: entries.filter((entry) => entry.staged && !entry.conflicted),
      actions: "staged",
    },
    {
      id: "changes",
      title: labels.unstagedChanges,
      entries: entries.filter((entry) => entry.unstaged && !entry.conflicted && !entry.untracked),
      actions: "unstaged",
    },
    {
      id: "untracked",
      title: labels.untrackedChanges,
      entries: entries.filter((entry) => entry.untracked),
      actions: "untracked",
    },
  ];
}

function statusLabel(entry: GitStatusEntry) {
  if (entry.conflicted) {
    return "C";
  }
  const combined = `${entry.indexStatus}${entry.worktreeStatus}`.trim();
  if (combined === "??") {
    return "U";
  }
  if (entry.indexStatus === "D" || entry.worktreeStatus === "D") {
    return "D";
  }
  if (entry.indexStatus === "A" || entry.worktreeStatus === "A") {
    return "A";
  }
  if (entry.indexStatus === "R" || entry.worktreeStatus === "R") {
    return "R";
  }
  return "M";
}

function statusClass(entry: GitStatusEntry) {
  if (entry.conflicted) {
    return "conflicted";
  }
  switch (statusLabel(entry)) {
    case "U":
      return "untracked";
    case "D":
      return "deleted";
    case "A":
      return "added";
    case "R":
      return "renamed";
    default:
      return "modified";
  }
}

function diffModeForSection(actions: SourceControlSection["actions"]): SourceControlDiffMode {
  return actions === "staged" ? "staged" : "unstaged";
}
