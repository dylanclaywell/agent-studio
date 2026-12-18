// Monaco setup for the diff view. Imported dynamically (see DiffView.vue), so the
// editor only loads when a diff is first shown. Each language's worker loads on first
// use; the editor worker computes the diffs.

import * as monaco from "monaco-editor";
import EditorWorker from "monaco-editor/editor/editor.worker?worker";
import JsonWorker from "monaco-editor/language/json/json.worker?worker";
import CssWorker from "monaco-editor/language/css/css.worker?worker";
import HtmlWorker from "monaco-editor/language/html/html.worker?worker";
import TsWorker from "monaco-editor/language/typescript/ts.worker?worker";
import { studioTheme } from "./palette";

self.MonacoEnvironment = {
  getWorker(_id: string, label: string) {
    if (label === "json") return new JsonWorker();
    if (["css", "scss", "less"].includes(label)) return new CssWorker();
    if (["html", "handlebars", "razor"].includes(label)) return new HtmlWorker();
    if (label === "typescript" || label === "javascript") return new TsWorker();
    return new EditorWorker();
  },
};

// The app's theme (palette.ts, mirroring style.css) over Monaco's built-in themes, so a
// diff sits on the same surfaces as the rest of the app, with the chosen accent.
export function defineStudioThemes(accent: string) {
  monaco.editor.defineTheme("studio-dark", studioTheme("dark", accent));
  monaco.editor.defineTheme("studio-light", studioTheme("light", accent));
}

export { monaco };
