// Monaco setup for the diff view. Imported dynamically (see DiffView.vue), so the
// editor only loads when a diff is first shown. Each language's worker loads on first
// use; the editor worker computes the diffs.

import * as monaco from "monaco-editor";
import EditorWorker from "monaco-editor/editor/editor.worker?worker";
import JsonWorker from "monaco-editor/language/json/json.worker?worker";
import CssWorker from "monaco-editor/language/css/css.worker?worker";
import HtmlWorker from "monaco-editor/language/html/html.worker?worker";
import TsWorker from "monaco-editor/language/typescript/ts.worker?worker";

self.MonacoEnvironment = {
  getWorker(_id: string, label: string) {
    if (label === "json") return new JsonWorker();
    if (["css", "scss", "less"].includes(label)) return new CssWorker();
    if (["html", "handlebars", "razor"].includes(label)) return new HtmlWorker();
    if (label === "typescript" || label === "javascript") return new TsWorker();
    return new EditorWorker();
  },
};

// The app's palette (see style.css) over Monaco's built-in themes, so a diff sits on the
// same navy as the rest of the app instead of VS Code's grey, with the chosen accent.
export function defineStudioThemes(accent: string) {
  monaco.editor.defineTheme("studio-dark", {
    base: "vs-dark",
    inherit: true,
    rules: [],
    colors: {
      "editor.background": "#15202c",
      "editorGutter.background": "#15202c",
      "editorWidget.background": "#1c2938",
      "editorWidget.border": "#364457",
      "editor.lineHighlightBackground": "#1c2938",
      "editorLineNumber.foreground": "#4c5a6c",
      "focusBorder": accent,
    },
  });
  monaco.editor.defineTheme("studio-light", {
    base: "vs",
    inherit: true,
    rules: [],
    colors: {
      "editorWidget.background": "#f5f7f9",
      "editorWidget.border": "#d8dfe7",
      "editorLineNumber.foreground": "#8e9cad",
      "focusBorder": accent,
    },
  });
}

export { monaco };
