import type { ReactNode } from "react";
import {
  Panel,
  PanelGroup,
  PanelResizeHandle,
} from "react-resizable-panels";

type IDELayoutProps = {
  explorer: ReactNode;
  editor: ReactNode;
  bottomPanel: ReactNode;
  rightSidebar: ReactNode;
  statusBar: ReactNode;
  explorerSize: number;
  rightSize: number;
  bottomSize: number;
  leftSidebarOpen: boolean;
  rightSidebarOpen: boolean;
  bottomPanelOpen: boolean;
  onHorizontalLayout: (sizes: number[]) => void;
  onVerticalLayout: (sizes: number[]) => void;
};

export function IDELayout({
  explorer,
  editor,
  bottomPanel,
  rightSidebar,
  statusBar,
  explorerSize,
  rightSize,
  bottomSize,
  leftSidebarOpen,
  rightSidebarOpen,
  bottomPanelOpen,
  onHorizontalLayout,
  onVerticalLayout,
}: IDELayoutProps) {
  return (
    <main className="v3-shell">
      <PanelGroup
        id="reml-ide-main-layout"
        direction="horizontal"
        className="v3-shell__body"
        onLayout={onHorizontalLayout}
      >
        {leftSidebarOpen ? (
          <>
            <Panel
              id="reml-ide-explorer-panel"
              order={1}
              defaultSize={explorerSize}
              minSize={12}
              maxSize={32}
              className="v3-shell__panel"
            >
              {explorer}
            </Panel>
            <PanelResizeHandle
              id="reml-ide-explorer-resize-handle"
              className="resize-handle resize-handle--vertical"
            />
          </>
        ) : null}
        <Panel
          id="reml-ide-workbench-panel"
          order={2}
          defaultSize={
            100 - (leftSidebarOpen ? explorerSize : 0) - (rightSidebarOpen ? rightSize : 0)
          }
          minSize={30}
          className="v3-shell__panel"
        >
          {bottomPanelOpen ? (
            <PanelGroup
              id="reml-ide-workbench-layout"
              direction="vertical"
              onLayout={onVerticalLayout}
            >
              <Panel
                id="reml-ide-editor-panel"
                order={1}
                defaultSize={100 - bottomSize}
                minSize={35}
                className="v3-shell__panel"
              >
                {editor}
              </Panel>
              <PanelResizeHandle
                id="reml-ide-bottom-resize-handle"
                className="resize-handle resize-handle--horizontal"
              />
              <Panel
                id="reml-ide-bottom-panel"
                order={2}
                defaultSize={bottomSize}
                minSize={16}
                maxSize={55}
                className="v3-shell__panel"
              >
                {bottomPanel}
              </Panel>
            </PanelGroup>
          ) : (
            <div className="v3-workbench-collapsed-bottom">
              <div className="v3-workbench-collapsed-bottom__editor">{editor}</div>
              <div className="v3-workbench-collapsed-bottom__strip">{bottomPanel}</div>
            </div>
          )}
        </Panel>
        {rightSidebarOpen ? (
          <>
            <PanelResizeHandle
              id="reml-ide-right-resize-handle"
              className="resize-handle resize-handle--vertical"
            />
            <Panel
              id="reml-ide-right-panel"
              order={3}
              defaultSize={rightSize}
              minSize={16}
              maxSize={32}
              className="v3-shell__panel"
            >
              {rightSidebar}
            </Panel>
          </>
        ) : null}
      </PanelGroup>
      {statusBar}
    </main>
  );
}
