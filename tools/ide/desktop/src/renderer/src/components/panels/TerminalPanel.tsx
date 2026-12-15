import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Play, RotateCcw, Square } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  onTerminalData,
  onTerminalExit,
  terminalCreate,
  terminalKill,
  terminalResize,
  terminalWrite,
  type TerminalExitEvent,
} from "@/electron";

export type TerminalSessionState = {
  id: string | null;
  shell: string | null;
  cwd: string | null;
  phase: "idle" | "starting" | "running" | "exited" | "error";
  error: string | null;
  exitCode: number | null;
  buffer: string;
};

export const INITIAL_TERMINAL_SESSION: TerminalSessionState = {
  id: null,
  shell: null,
  cwd: null,
  phase: "idle",
  error: null,
  exitCode: null,
  buffer: "",
};

type TerminalPanelProps = {
  cwd: string | null;
  session: TerminalSessionState;
  labels: TerminalPanelLabels;
  enabled: boolean;
  autoStart: boolean;
  bufferLimitChars: number;
  fitOnResize: boolean;
  onSessionChange: (session: TerminalSessionState) => void;
};

export type TerminalPanelLabels = {
  title: string;
  start: string;
  restart: string;
  kill: string;
  disabledTitle: string;
  disabledDetail: string;
  connected: (shell: string, cwd: string) => string;
  exited: (exitCode: number | null) => string;
  status: Record<TerminalSessionState["phase"], string>;
  runningShell: (shell: string) => string;
  cwd: (basename: string) => string;
};

export function TerminalPanel({
  cwd,
  session,
  labels,
  enabled,
  autoStart,
  bufferLimitChars,
  fitOnResize,
  onSessionChange,
}: TerminalPanelProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const sessionIdRef = useRef<string | null>(session.id);
  const sessionRef = useRef<TerminalSessionState>(session);
  const lastSizeRef = useRef<{ cols: number; rows: number } | null>(null);
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    sessionIdRef.current = session.id;
    sessionRef.current = session;
  }, [session]);

  const updateSession = useCallback(
    (next: TerminalSessionState) => {
      sessionRef.current = next;
      sessionIdRef.current = next.id;
      onSessionChange(next);
    },
    [onSessionChange],
  );

  const appendToSessionBuffer = useCallback(
    (text: string) => {
      const current = sessionRef.current;
      updateSession({
        ...current,
        buffer: trimTerminalBuffer(current.buffer + text, bufferLimitChars),
      });
    },
    [bufferLimitChars, updateSession],
  );

  const fitAndResize = useCallback(() => {
    if (!fitOnResize) {
      return;
    }
    const terminal = terminalRef.current;
    const fitAddon = fitAddonRef.current;
    if (!terminal || !fitAddon) {
      return;
    }
    try {
      fitAddon.fit();
      const nextSize = { cols: terminal.cols, rows: terminal.rows };
      const previousSize = lastSizeRef.current;
      lastSizeRef.current = nextSize;
      if (
        sessionIdRef.current &&
        (!previousSize ||
          previousSize.cols !== nextSize.cols ||
          previousSize.rows !== nextSize.rows)
      ) {
        void terminalResize(sessionIdRef.current, nextSize.cols, nextSize.rows);
      }
    } catch (error) {
      console.warn("[reml-ide] terminal fit failed", error);
    }
  }, [fitOnResize]);

  const startSession = useCallback(async () => {
    if (!enabled || starting) {
      return;
    }
    setStarting(true);
    updateSession({
      ...INITIAL_TERMINAL_SESSION,
      phase: "starting",
    });
    try {
      const terminal = terminalRef.current;
      const result = await terminalCreate({
        cwd,
        cols: terminal?.cols ?? 80,
        rows: terminal?.rows ?? 24,
      });
      const banner = `\x1b[2m${labels.connected(result.shell, result.cwd)}\x1b[0m\r\n`;
      sessionIdRef.current = result.id;
      updateSession({
        id: result.id,
        shell: result.shell,
        cwd: result.cwd,
        phase: "running",
        error: null,
        exitCode: null,
        buffer: banner,
      });
      terminal?.write(banner);
      window.requestAnimationFrame(fitAndResize);
    } catch (error) {
      updateSession({
        ...INITIAL_TERMINAL_SESSION,
        phase: "error",
        error: String(error),
      });
    } finally {
      setStarting(false);
    }
  }, [cwd, enabled, fitAndResize, labels, starting, updateSession]);

  const stopSession = useCallback(async () => {
    if (!session.id) {
      return;
    }
    await terminalKill(session.id);
  }, [session.id]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host || terminalRef.current) {
      return;
    }

    const terminal = new Terminal({
      allowProposedApi: false,
      convertEol: true,
      cursorBlink: true,
      fontFamily: '"SF Mono", "Menlo", "Monaco", monospace',
      fontSize: 12,
      lineHeight: 1.18,
      scrollback: 5000,
      theme: {
        background: "#1b1c1f",
        foreground: "#d7dade",
        cursor: "#f0c15b",
        selectionBackground: "#315f7d",
      },
    });
    const fitAddon = new FitAddon();
    terminal.loadAddon(fitAddon);
    terminal.open(host);
    terminalRef.current = terminal;
    fitAddonRef.current = fitAddon;
    if (sessionRef.current.buffer) {
      terminal.write(sessionRef.current.buffer);
    }

    const dataDisposable = terminal.onData((data) => {
      const id = sessionIdRef.current;
      if (id) {
        void terminalWrite(id, data);
      }
    });

    if (fitOnResize) {
      window.requestAnimationFrame(fitAndResize);
    }
    const resizeObserver = new ResizeObserver(() => {
      if (fitOnResize) {
        window.requestAnimationFrame(fitAndResize);
      }
    });
    resizeObserver.observe(host);

    return () => {
      resizeObserver.disconnect();
      dataDisposable.dispose();
      terminalRef.current = null;
      fitAddonRef.current = null;
      terminal.dispose();
    };
  }, [fitAndResize, fitOnResize]);

  useEffect(() => {
    const disposeData = onTerminalData((event) => {
      if (event.id === sessionIdRef.current) {
        terminalRef.current?.write(event.data);
        appendToSessionBuffer(event.data);
      }
    });
    const disposeExit = onTerminalExit((event: TerminalExitEvent) => {
      if (event.id !== sessionIdRef.current) {
        return;
      }
      sessionIdRef.current = null;
      const exitText = `\r\n\x1b[2m${labels.exited(event.exitCode)}\x1b[0m\r\n`;
      terminalRef.current?.write(exitText);
      const current = sessionRef.current;
      updateSession({
        id: null,
        shell: current.shell,
        cwd: current.cwd,
        phase: "exited",
        error: null,
        exitCode: event.exitCode,
        buffer: trimTerminalBuffer(current.buffer + exitText, bufferLimitChars),
      });
    });
    return () => {
      disposeData();
      disposeExit();
    };
  }, [appendToSessionBuffer, bufferLimitChars, labels, updateSession]);

  useEffect(() => {
    if (enabled && autoStart && session.phase === "idle" && !session.id) {
      void startSession();
    }
  }, [autoStart, enabled, session.id, session.phase, startSession]);

  if (!enabled) {
    return (
      <div className="bottom-content terminal-panel">
        <div className="bottom-content__header terminal-panel__header">
          <div className="terminal-panel__status">
            <h2 className="sr-only">{labels.title}</h2>
            <span className="terminal-panel__phase terminal-panel__phase--idle">
              {labels.disabledTitle}
            </span>
          </div>
        </div>
        <div className="bottom-content__body">
          <div className="empty-panel-state">
            <strong>{labels.disabledTitle}</strong>
            <p>{labels.disabledDetail}</p>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="bottom-content terminal-panel">
      <div className="bottom-content__header terminal-panel__header">
        <div className="terminal-panel__status">
          <h2 className="sr-only">{labels.title}</h2>
          <span className={`terminal-panel__phase terminal-panel__phase--${session.phase}`}>
            {terminalStatusLabel(session, labels)}
          </span>
          {session.cwd ? (
            <span className="terminal-panel__cwd" title={session.cwd}>
              {terminalCwdLabel(session.cwd, labels)}
            </span>
          ) : null}
        </div>
        <div className="panel-metrics">
          <button
            type="button"
            className="icon-button"
            title={labels.start}
            aria-label={labels.start}
            disabled={Boolean(session.id) || starting}
            onClick={() => void startSession()}
          >
            <Play size={14} strokeWidth={2} />
          </button>
          <button
            type="button"
            className="icon-button"
            title={labels.restart}
            aria-label={labels.restart}
            onClick={() => {
              void stopSession().finally(() => startSession());
            }}
          >
            <RotateCcw size={14} strokeWidth={2} />
          </button>
          <button
            type="button"
            className="icon-button"
            title={labels.kill}
            aria-label={labels.kill}
            disabled={!session.id}
            onClick={() => void stopSession()}
          >
            <Square size={13} strokeWidth={2} />
          </button>
        </div>
      </div>
      <div className="bottom-content__body bottom-content__body--terminal">
        {session.error ? (
          <div className="terminal-panel__error">{session.error}</div>
        ) : null}
        <div ref={hostRef} className="terminal-panel__host" />
      </div>
    </div>
  );
}

function trimTerminalBuffer(value: string, limit: number) {
  if (value.length <= limit) {
    return value;
  }
  return value.slice(value.length - limit);
}

function terminalStatusLabel(session: TerminalSessionState, labels: TerminalPanelLabels) {
  switch (session.phase) {
    case "starting":
      return labels.status.starting;
    case "running":
      return session.shell ? labels.runningShell(terminalShellLabel(session.shell)) : labels.status.running;
    case "exited":
      return labels.exited(session.exitCode);
    case "error":
      return labels.status.error;
    case "idle":
    default:
      return labels.status.idle;
  }
}

function terminalShellLabel(shell: string) {
  const parts = shell.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? shell;
}

function terminalCwdLabel(cwd: string, labels: TerminalPanelLabels) {
  const parts = cwd.split(/[\\/]/).filter(Boolean);
  const basename = parts[parts.length - 1];
  return basename ? labels.cwd(basename) : cwd;
}
