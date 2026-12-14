import * as monaco from "monaco-editor";
import EditorWorker from "monaco-editor/editor/editor.worker?worker";
import JsonWorker from "monaco-editor/language/json/json.worker?worker";
import CssWorker from "monaco-editor/language/css/css.worker?worker";
import HtmlWorker from "monaco-editor/language/html/html.worker?worker";
import TsWorker from "monaco-editor/language/typescript/ts.worker?worker";
import { api, type Settings } from "../ipc";
import { basename, isUnder, useStore } from "../store";

self.MonacoEnvironment = {
  getWorker(_id: string, label: string) {
    if (label === "json") return new JsonWorker();
    if (["css", "scss", "less"].includes(label)) return new CssWorker();
    if (["html", "handlebars", "razor"].includes(label)) return new HtmlWorker();
    if (label === "typescript" || label === "javascript") return new TsWorker();
    return new EditorWorker();
  },
};

// No LSP / project context: keep syntax errors, drop "cannot find module" noise.
for (const d of [monaco.typescript.typescriptDefaults, monaco.typescript.javascriptDefaults]) {
  d.setDiagnosticsOptions({ noSemanticValidation: true });
  d.setCompilerOptions({
    jsx: monaco.typescript.JsxEmit.Preserve,
    target: monaco.typescript.ScriptTarget.ESNext,
    allowNonTsExtensions: true,
    allowJs: true,
  });
}

monaco.editor.defineTheme("ide-dark", {
  base: "vs-dark",
  inherit: true,
  rules: [],
  colors: {
    "editor.background": "#0b0b0c",
    "editorGutter.background": "#0b0b0c",
    "editor.lineHighlightBackground": "#141417",
    "editorLineNumber.foreground": "#4a4a52",
    "editorLineNumber.activeForeground": "#a0a0a8",
    "editorWidget.background": "#141416",
    "editorOverviewRuler.border": "#00000000",
  },
});
monaco.editor.defineTheme("ide-light", {
  base: "vs",
  inherit: true,
  rules: [],
  colors: {
    "editor.background": "#ffffff",
    "editorGutter.background": "#ffffff",
    "editor.lineHighlightBackground": "#f5f5f7",
    "editorLineNumber.foreground": "#b0b0b8",
    "editorOverviewRuler.border": "#00000000",
  },
});

export { monaco };

export const editorOptions = (s: Settings): monaco.editor.IEditorOptions => ({
  fontFamily: `"${s.monoFont}", "SF Mono", Menlo, monospace`,
  fontSize: s.fontSize,
  minimap: { enabled: false },
  scrollBeyondLastLine: false,
  smoothScrolling: true,
  renderLineHighlight: "line",
  padding: { top: 8 },
});

export function setEditorTheme(dark: boolean, s: Settings) {
  monaco.editor.setTheme(dark ? "ide-dark" : "ide-light");
  for (const e of monaco.editor.getEditors()) e.updateOptions(editorOptions(s));
}

// ---------- models (outlive editor instances so undo + unsaved edits survive tab switches) ----------
//
// A Monaco model's URI never changes, so a rename can't move the model to a new URI. Instead the
// lookup moves: `models` maps the model's *current* path to the model, and a rename just updates
// that map (see `renameModels`). `at` is the reverse lookup, so `onDidChangeContent` (whose closure
// is set up once, at open time) can find a model's current path even after it's been renamed.

/** Language id for a path's extension, used both for Monaco model language and the diff editor. */
export const languageFor = (path: string) => {
  const ext = path.slice(path.lastIndexOf(".")).toLowerCase();
  return monaco.languages.getLanguages().find((l) => l.extensions?.includes(ext) || l.filenames?.includes(basename(path)))?.id ?? "plaintext";
};

const models = new Map<string, monaco.editor.ITextModel>(); // current path → model
const at = new WeakMap<monaco.editor.ITextModel, string>(); // model → current path
const saved = new WeakMap<monaco.editor.ITextModel, number>(); // model → alternative version id at last load/save
const uri = (path: string) => monaco.Uri.file(path);
export const modelFor = (path: string) => models.get(path) ?? null;

function setDirty(path: string, dirty: boolean) {
  if (!!useStore.getState().dirty[path] === dirty) return;
  useStore.setState((s) => ({ dirty: { ...s.dirty, [path]: dirty } }));
}

export async function openModel(path: string) {
  const existing = modelFor(path);
  if (existing) return existing;
  const text = await api.readFile(path);
  const existing2 = modelFor(path);
  if (existing2) return existing2;
  // A renamed model may still hold this URI; give the new model a distinct one.
  const u = monaco.editor.getModel(uri(path)) ? uri(path).with({ fragment: crypto.randomUUID() }) : uri(path);
  const model = monaco.editor.createModel(text, languageFor(path), u);
  models.set(path, model);
  at.set(model, path);
  saved.set(model, model.getAlternativeVersionId());
  model.onDidChangeContent(() => {
    const p = at.get(model)!;
    setDirty(p, model.getAlternativeVersionId() !== saved.get(model));
  });
  return model;
}

export async function saveModel(path: string) {
  const model = modelFor(path);
  if (!model) return;
  const version = model.getAlternativeVersionId();
  await api.writeFile(path, model.getValue());
  saved.set(model, version);
  setDirty(path, model.getAlternativeVersionId() !== version);
}

export function disposeModel(path: string) {
  const model = modelFor(path);
  model?.dispose();
  models.delete(path);
  setDirty(path, false);
}

/** Disposes every model under `prefix` (itself or a descendant), tab or no tab — a model can
 * outlive its tab (e.g. `removeSpace` drops a view without touching its file models), and a
 * leftover one would come back as a stale buffer for a new file created at the same path. */
export function disposeModelsUnder(prefix: string) {
  for (const p of [...models.keys()]) if (isUnder(p, prefix)) disposeModel(p);
}

/** External change: reload only a clean buffer whose disk content really differs (our own save echoes back). */
export async function reloadIfClean(path: string) {
  const model = modelFor(path);
  if (!model || model.getAlternativeVersionId() !== saved.get(model)) return;
  const text = await api.readFile(path).catch(() => null);
  if (text === null || text === model.getValue() || model.isDisposed()) return;
  model.pushEditOperations([], [{ range: model.getFullModelRange(), text }], () => null);
  saved.set(model, model.getAlternativeVersionId());
}

// ponytail: renamed models keep their old URI; the TS language service sees the old filename until the tab is reopened.
/** Moves every model under `from` (itself or a descendant, e.g. a renamed folder) to the matching
 * path under `to`, and moves its dirty flag along with it. Runs synchronously so no watcher or
 * re-render can observe the old and new paths both pointing at (or missing) a model. */
export function renameModels(from: string, to: string) {
  const moves = [...models.entries()].filter(([p]) => isUnder(p, from));
  if (!moves.length) return;
  useStore.setState((s) => {
    const dirty = { ...s.dirty };
    for (const [p, m] of moves) {
      const next = to + p.slice(from.length);
      // A model already sitting at `next` (e.g. a tab left open on a file the backend allowed as
      // a rename target) would otherwise leak and be shadowed by `m`.
      if (next !== p) models.get(next)?.dispose();
      models.delete(p);
      models.set(next, m);
      at.set(m, next);
      monaco.editor.setModelLanguage(m, languageFor(next));
      if (p in dirty) {
        dirty[next] = dirty[p];
        delete dirty[p];
      }
    }
    return { dirty };
  });
}

/** Lines of the top-level `"scripts": { ... }` block in a package.json model. */
export function packageScriptLines(model: monaco.editor.ITextModel) {
  const out: { line: number; name: string }[] = [];
  const lines = model.getLinesContent();
  const start = lines.findIndex((l) => /^\s{0,4}"scripts"\s*:\s*\{\s*$/.test(l));
  if (start < 0) return out;
  for (let i = start + 1; i < lines.length && !/^\s*\}/.test(lines[i]); i++) {
    const m = lines[i].match(/^\s*"([^"]+)"\s*:/);
    if (m) out.push({ line: i + 1, name: m[1] });
  }
  return out;
}
