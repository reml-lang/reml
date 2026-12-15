import { useMemo } from "react";
import {
  workspaceCreateDirectory,
  workspaceCreateFile,
  workspaceDeleteEntry,
  workspaceRenameEntry,
} from "@/electron";

type ToastLevel = "info" | "success" | "warning" | "error";

type WorkspaceEntryActionsParams = {
  rootPath: string | null;
  reloadTree: () => Promise<void>;
  openDocument: (path: string) => Promise<void>;
  removePath: (path: string) => void;
  removePathTree: (path: string) => void;
  renamePath: (oldPath: string, newPath: string) => void;
  renamePathTree: (oldPath: string, newPath: string) => void;
  removeDiagnosticsPath: (path: string) => void;
  removeDiagnosticsPathTree: (path: string) => void;
  renameDiagnosticsPath: (oldPath: string, newPath: string) => void;
  renameDiagnosticsPathTree: (oldPath: string, newPath: string) => void;
  clearTaskResultsForPath: (path: string) => void;
  clearTaskResultsForPathTree: (path: string) => void;
  moveViewState: (fromPath: string, toPath: string) => void;
  moveViewStatesUnder: (fromPath: string, toPath: string) => void;
  disposeEditorModel: (path: string) => void;
  disposeEditorModelsUnder: (path: string) => void;
  forgetDocumentRuntimeState: (path: string) => void;
  appendSystemLog: (line: string) => void;
  addToast: (toast: { level: ToastLevel; title: string; detail?: string }) => void;
};

export function useWorkspaceEntryActions({
  rootPath,
  reloadTree,
  openDocument,
  removePath,
  removePathTree,
  renamePath,
  renamePathTree,
  removeDiagnosticsPath,
  removeDiagnosticsPathTree,
  renameDiagnosticsPath,
  renameDiagnosticsPathTree,
  clearTaskResultsForPath,
  clearTaskResultsForPathTree,
  moveViewState,
  moveViewStatesUnder,
  disposeEditorModel,
  disposeEditorModelsUnder,
  forgetDocumentRuntimeState,
  appendSystemLog,
  addToast,
}: WorkspaceEntryActionsParams) {
  return useMemo(
    () => ({
      createFile: async (parentPath: string, name: string) => {
        if (!rootPath) {
          return;
        }

        try {
          const result = await workspaceCreateFile(rootPath, parentPath, name);
          await reloadTree();
          await openDocument(resolveWorkspaceNodePath(rootPath, result.path));
          appendSystemLog(`[workspace] created file ${result.path}`);
        } catch (error) {
          appendSystemLog(`[workspace] create file failed ${String(error)}`);
        }
      },
      createDirectory: async (parentPath: string, name: string) => {
        if (!rootPath) {
          return;
        }

        try {
          const result = await workspaceCreateDirectory(rootPath, parentPath, name);
          await reloadTree();
          appendSystemLog(`[workspace] created directory ${result.path}`);
        } catch (error) {
          appendSystemLog(`[workspace] create directory failed ${String(error)}`);
        }
      },
      deleteEntry: async (targetPath: string, isDir: boolean) => {
        if (!rootPath) {
          return;
        }

        try {
          await workspaceDeleteEntry(rootPath, targetPath);
          if (isDir) {
            removePathTree(targetPath);
            removeDiagnosticsPathTree(targetPath);
            clearTaskResultsForPathTree(targetPath);
            disposeEditorModelsUnder(targetPath);
          } else {
            removePath(targetPath);
            removeDiagnosticsPath(targetPath);
            clearTaskResultsForPath(targetPath);
            disposeEditorModel(targetPath);
          }
          forgetDocumentRuntimeState(targetPath);
          await reloadTree();
          appendSystemLog(`[workspace] deleted ${targetPath}`);
          addToast({
            level: "success",
            title: "Workspace entry を削除しました",
            detail: targetPath,
          });
        } catch (error) {
          appendSystemLog(`[workspace] delete failed ${String(error)}`);
          addToast({
            level: "error",
            title: "Workspace entry の削除に失敗しました",
            detail: String(error),
          });
        }
      },
      renameEntry: async (targetPath: string, isDir: boolean, newName: string) => {
        if (!rootPath) {
          return;
        }

        try {
          const result = await workspaceRenameEntry(rootPath, targetPath, newName);
          const renamedPath = resolveWorkspaceNodePath(rootPath, result.path);
          if (isDir) {
            moveViewStatesUnder(targetPath, renamedPath);
            disposeEditorModelsUnder(targetPath);
            renamePathTree(targetPath, renamedPath);
            renameDiagnosticsPathTree(targetPath, renamedPath);
            clearTaskResultsForPathTree(targetPath);
          } else {
            moveViewState(targetPath, renamedPath);
            disposeEditorModel(targetPath);
            renamePath(targetPath, renamedPath);
            renameDiagnosticsPath(targetPath, renamedPath);
            clearTaskResultsForPath(targetPath);
          }
          forgetDocumentRuntimeState(targetPath);
          await reloadTree();
          appendSystemLog(`[workspace] renamed ${targetPath} -> ${renamedPath}`);
          addToast({
            level: "success",
            title: "Workspace entry を rename しました",
            detail: `${targetPath} -> ${renamedPath}`,
          });
        } catch (error) {
          appendSystemLog(`[workspace] rename failed ${String(error)}`);
          addToast({
            level: "error",
            title: "Workspace entry の rename に失敗しました",
            detail: String(error),
          });
        }
      },
    }),
    [
      addToast,
      appendSystemLog,
      disposeEditorModel,
      disposeEditorModelsUnder,
      forgetDocumentRuntimeState,
      moveViewState,
      moveViewStatesUnder,
      openDocument,
      reloadTree,
      removeDiagnosticsPath,
      removeDiagnosticsPathTree,
      removePath,
      removePathTree,
      renameDiagnosticsPath,
      renameDiagnosticsPathTree,
      clearTaskResultsForPath,
      clearTaskResultsForPathTree,
      renamePath,
      renamePathTree,
      rootPath,
    ],
  );
}

function resolveWorkspaceNodePath(rootPath: string, nodePath: string) {
  if (!nodePath) {
    return rootPath;
  }
  return `${rootPath.replace(/\/+$/, "")}/${nodePath.replace(/^\/+/, "")}`;
}
