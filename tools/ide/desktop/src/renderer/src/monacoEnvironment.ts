import editorWorker from "monaco-editor/esm/vs/editor/editor.worker?worker";
import cssWorker from "monaco-editor/esm/vs/language/css/css.worker?worker";
import htmlWorker from "monaco-editor/esm/vs/language/html/html.worker?worker";
import jsonWorker from "monaco-editor/esm/vs/language/json/json.worker?worker";
import tsWorker from "monaco-editor/esm/vs/language/typescript/ts.worker?worker";
import type * as Monaco from "monaco-editor";

let configured = false;
let themeConfigured = false;

export const REML_MONACO_THEME = "reml-ide-dark";

export function setupMonacoEnvironment() {
  if (configured) {
    return;
  }

  const globalScope = globalThis as typeof globalThis & {
    MonacoEnvironment?: {
      getWorker?: (_moduleId: string, label: string) => Worker;
    };
  };

  globalScope.MonacoEnvironment = {
    getWorker(_moduleId: string, label: string) {
      switch (label) {
        case "json":
          return new jsonWorker();
        case "css":
        case "scss":
        case "less":
          return new cssWorker();
        case "html":
        case "handlebars":
        case "razor":
          return new htmlWorker();
        case "typescript":
        case "javascript":
          return new tsWorker();
        default:
          return new editorWorker();
      }
    },
  };

  configured = true;
}

export function applyMonacoTheme(monaco: typeof Monaco) {
  if (!themeConfigured) {
    monaco.editor.defineTheme(REML_MONACO_THEME, {
      base: "vs-dark",
      inherit: true,
      rules: [
        { token: "comment", foreground: "6E7685" },
        { token: "keyword", foreground: "F0C15B", fontStyle: "bold" },
        { token: "keyword.declaration", foreground: "F0C15B", fontStyle: "bold" },
        { token: "keyword.control", foreground: "F48771", fontStyle: "bold" },
        { token: "identifier", foreground: "D7DBE2" },
        { token: "function", foreground: "7CC7FF" },
        { token: "type.identifier", foreground: "78D0B1" },
        { token: "type.builtin", foreground: "4EC9B0", fontStyle: "bold" },
        { token: "constant.language", foreground: "C8A8FF", fontStyle: "bold" },
        { token: "number", foreground: "7FD0FF" },
        { token: "string", foreground: "9AD4A9" },
        { token: "string.escape", foreground: "F7C97F" },
        { token: "delimiter", foreground: "8B93A1" },
        { token: "operator", foreground: "E2E6ED" },
      ],
      colors: {
        "editor.background": "#18191B",
        "editor.foreground": "#D7DBE2",
        "editorLineNumber.foreground": "#666D78",
        "editorLineNumber.activeForeground": "#C3C9D4",
        "editorCursor.foreground": "#43B4FF",
        "editor.selectionBackground": "#24445D",
        "editor.inactiveSelectionBackground": "#233341",
        "editor.selectionHighlightBackground": "#2B4254",
        "editor.wordHighlightBackground": "#2A3946",
        "editor.wordHighlightStrongBackground": "#314757",
        "editor.findMatchBackground": "#8A6930",
        "editor.findMatchHighlightBackground": "#524227",
        "editor.lineHighlightBackground": "#21242A",
        "editor.lineHighlightBorder": "#00000000",
        "editorIndentGuide.background1": "#2C3138",
        "editorIndentGuide.activeBackground1": "#404854",
        "editorWhitespace.foreground": "#2F343B",
        "editorGutter.background": "#18191B",
        "editorBracketMatch.background": "#2F4354",
        "editorBracketMatch.border": "#4F718E",
        "editorOverviewRuler.border": "#00000000",
        "editorHoverWidget.background": "#22252A",
        "editorHoverWidget.border": "#34373C",
        "editorWidget.background": "#22252A",
        "editorWidget.border": "#34373C",
        "editorSuggestWidget.background": "#202226",
        "editorSuggestWidget.border": "#34373C",
        "editorSuggestWidget.selectedBackground": "#273847",
        "editorSuggestWidget.foreground": "#D7DBE2",
        "editorSuggestWidget.highlightForeground": "#43B4FF",
        "minimap.background": "#18191B",
        "scrollbarSlider.background": "#ffffff18",
        "scrollbarSlider.hoverBackground": "#ffffff28",
        "scrollbarSlider.activeBackground": "#ffffff34",
      },
    });
    themeConfigured = true;
  }

  monaco.editor.setTheme(REML_MONACO_THEME);
}
