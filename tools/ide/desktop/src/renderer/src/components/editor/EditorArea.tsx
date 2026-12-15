import type { DragEvent, MouseEvent, ReactNode } from "react";
import { useState } from "react";
import { ChevronRight, Columns2, PanelLeftOpen, PanelRightOpen, Settings } from "lucide-react";
import type { EditorTab } from "@/types";

type DiagnosticsSummary = {
  errors: number;
  warnings: number;
  infos: number;
  stale: number;
  running: number;
};

type EditorAreaProps = {
  tabs: EditorTab[];
  activePath: string | null;
  isTabDirty: (path: string) => boolean;
  onSelectTab: (path: string) => void;
  onCloseTab: (path: string) => void;
  onReorderTab: (sourcePath: string, targetPath: string, position?: "before" | "after") => void;
  onPinTab: (path: string) => void;
  onNativeContextMenu: (path: string, pinned: boolean) => void;
  onSplitRight: () => void;
  leftSidebarOpen: boolean;
  onOpenLeftSidebar: () => void;
  rightSidebarOpen: boolean;
  onOpenRightSidebar: () => void;
  onOpenSettings: () => void;
  breadcrumbs: string[];
  onSelectBreadcrumb: (index: number) => void;
  gitStatusForPath?: (path: string) => string | null;
  diagnosticsSummaryForPath?: (path: string) => DiagnosticsSummary;
  labels: EditorAreaLabels;
  children: ReactNode;
};

export type EditorAreaLabels = {
  openDocuments: string;
  leftPanelActions: string;
  openLeftSidebar: string;
  closeTab: (title: string) => string;
  noFileSelected: string;
  editorActions: string;
  splitRight: string;
  openRightSidebar: string;
  settings: string;
  breadcrumbs: string;
  stale: string;
  closeDiff: string;
};

export function EditorArea({
  tabs,
  activePath,
  isTabDirty,
  onSelectTab,
  onCloseTab,
  onReorderTab,
  onPinTab,
  onNativeContextMenu,
  onSplitRight,
  leftSidebarOpen,
  onOpenLeftSidebar,
  rightSidebarOpen,
  onOpenRightSidebar,
  onOpenSettings,
  breadcrumbs,
  onSelectBreadcrumb,
  gitStatusForPath,
  diagnosticsSummaryForPath,
  labels,
  children,
}: EditorAreaProps) {
  const [draggingPath, setDraggingPath] = useState<string | null>(null);
  const [dropIndicator, setDropIndicator] = useState<{
    path: string;
    position: "before" | "after";
  } | null>(null);
  const openContextMenu = (event: MouseEvent, tab: EditorTab) => {
    event.preventDefault();
    onNativeContextMenu(tab.path, Boolean(tab.pinned));
  };
  const startDrag = (event: DragEvent, path: string) => {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", path);
    setDraggingPath(path);
  };
  const tabDropPosition = (event: DragEvent<HTMLElement>) => {
    const bounds = event.currentTarget.getBoundingClientRect();
    return event.clientX < bounds.left + bounds.width / 2 ? "before" : "after";
  };
  const clearDragState = () => {
    setDraggingPath(null);
    setDropIndicator(null);
  };
  const dropTab = (event: DragEvent<HTMLElement>, targetPath: string) => {
    event.preventDefault();
    const sourcePath = event.dataTransfer.getData("text/plain") || draggingPath;
    const position = tabDropPosition(event);
    if (sourcePath && sourcePath !== targetPath) {
      onReorderTab(sourcePath, targetPath, position);
    }
    clearDragState();
  };

  return (
    <section className="panel-shell panel-shell--editor">
      <div className="tabbar-v3" role="tablist" aria-label={labels.openDocuments}>
        {!leftSidebarOpen ? (
          <div className="tabbar-v3__toolbar tabbar-v3__toolbar--left" aria-label={labels.leftPanelActions}>
            <button
              type="button"
              className="tabbar-v3__toolbar-button"
              onClick={onOpenLeftSidebar}
              aria-label={labels.openLeftSidebar}
              title={labels.openLeftSidebar}
            >
              <PanelLeftOpen size={16} strokeWidth={2} />
            </button>
          </div>
        ) : null}
        {tabs.length > 0 ? (
          tabs.map((tab) => {
            const diagnosticsSummary = diagnosticsSummaryForPath?.(tab.path);
            const dropPosition =
              dropIndicator?.path === tab.path ? dropIndicator.position : null;
            return (
              <div
                key={tab.path}
                className={`tabbar-v3__tab${tab.path === activePath ? " tabbar-v3__tab--active" : ""}${tab.path === draggingPath ? " tabbar-v3__tab--dragging" : ""}${dropPosition ? ` tabbar-v3__tab--drop-${dropPosition}` : ""}`}
                draggable
                onContextMenu={(event) => openContextMenu(event, tab)}
                onDragStart={(event) => startDrag(event, tab.path)}
                onDragOver={(event) => {
                  event.preventDefault();
                  event.dataTransfer.dropEffect = "move";
                  if (draggingPath && draggingPath !== tab.path) {
                    const position = tabDropPosition(event);
                    setDropIndicator((current) =>
                      current?.path === tab.path && current.position === position
                        ? current
                        : { path: tab.path, position },
                    );
                  } else {
                    setDropIndicator(null);
                  }
                }}
                onDragLeave={(event) => {
                  if (event.currentTarget.contains(event.relatedTarget as Node | null)) {
                    return;
                  }
                  if (dropIndicator?.path === tab.path) {
                    setDropIndicator(null);
                  }
                }}
                onDrop={(event) => dropTab(event, tab.path)}
                onDragEnd={clearDragState}
                onDoubleClick={() => onPinTab(tab.path)}
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={tab.path === activePath}
                  className="tabbar-v3__tab-button"
                  onClick={() => onSelectTab(tab.path)}
                >
                  <span
                    className={`tabbar-v3__label${tab.pinned ? "" : " tabbar-v3__label--unpinned"}`}
                  >
                    {tab.title}
                  </span>
                  {gitStatusForPath?.(tab.path) ? (
                    <span
                      className={`git-decoration${
                        gitStatusForPath(tab.path) === "C" ? " git-decoration--conflict" : ""
                      }`}
                    >
                      {gitStatusForPath(tab.path)}
                    </span>
                  ) : null}
                  {diagnosticsSummary && diagnosticsSummary.errors > 0 ? (
                    <span className="diagnostic-decoration diagnostic-decoration--error">
                      {diagnosticsSummary.errors}
                    </span>
                  ) : null}
                  {diagnosticsSummary &&
                  diagnosticsSummary.errors === 0 &&
                  diagnosticsSummary.warnings > 0 ? (
                    <span className="diagnostic-decoration diagnostic-decoration--warning">
                      {diagnosticsSummary.warnings}
                    </span>
                  ) : null}
                  {diagnosticsSummary && diagnosticsSummary.stale > 0 ? (
                    <span className="diagnostic-decoration diagnostic-decoration--stale">{labels.stale}</span>
                  ) : null}
                  {isTabDirty(tab.path) ? <span className="tabbar-v3__dirty" /> : null}
                </button>
                <button
                  type="button"
                  aria-label={labels.closeTab(tab.title)}
                  className="tabbar-v3__close"
                  onClick={() => onCloseTab(tab.path)}
                >
                  ×
                </button>
              </div>
            );
          })
        ) : (
          <div className="tabbar-v3__empty">{labels.noFileSelected}</div>
        )}
        <div className="tabbar-v3__toolbar" aria-label={labels.editorActions}>
          <button
            type="button"
            className="tabbar-v3__toolbar-button"
            onClick={onSplitRight}
            disabled={!activePath}
            aria-label={labels.splitRight}
            title={labels.splitRight}
          >
            <Columns2 size={16} strokeWidth={2} />
          </button>
          {!rightSidebarOpen ? (
            <>
              <button
                type="button"
                className="tabbar-v3__toolbar-button"
                onClick={onOpenSettings}
                aria-label={labels.settings}
                title={labels.settings}
              >
                <Settings size={16} strokeWidth={2} />
              </button>
              <button
                type="button"
                className="tabbar-v3__toolbar-button"
                onClick={onOpenRightSidebar}
                aria-label={labels.openRightSidebar}
                title={labels.openRightSidebar}
              >
                <PanelRightOpen size={16} strokeWidth={2} />
              </button>
            </>
          ) : null}
        </div>
      </div>
      {breadcrumbs.length > 0 ? (
        <nav className="breadcrumbs-v3" aria-label={labels.breadcrumbs}>
          {breadcrumbs.map((crumb, index) => {
            const isLast = index === breadcrumbs.length - 1;
            return (
              <span key={`${crumb}-${index}`} className="breadcrumbs-v3__item">
                <button type="button" onClick={() => onSelectBreadcrumb(index)}>
                  {crumb}
                </button>
                {!isLast ? (
                  <ChevronRight
                    className="breadcrumbs-v3__separator"
                    size={13}
                    strokeWidth={2}
                    aria-hidden="true"
                  />
                ) : null}
              </span>
            );
          })}
        </nav>
      ) : null}
      <div className="editor-area-v3">{children}</div>
    </section>
  );
}
