import { useEffect, useImperativeHandle, useRef, type Ref } from "react";
import { isolateHistory, undo, redo } from "@codemirror/commands";
import { invoke } from "@tauri-apps/api/core";
import { assistance, type Schema } from "../schema";
import { closeSearchPanel, getSearchQuery, openSearchPanel, searchPanelOpen, setSearchQuery } from "@codemirror/search";
import { basicSetup } from "codemirror";
import { yaml } from "@codemirror/lang-yaml";
import { xml } from "@codemirror/lang-xml";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { json } from "@codemirror/lang-json";
import { indentUnit, HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { setDiagnostics, type Diagnostic } from "@codemirror/lint";
import { Compartment, EditorState } from "@codemirror/state";
import { placeholder, EditorView, gutter, GutterMarker } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import type { Dialect, DiagnosticInfo, TextEdit } from "../api";

export interface EditorHandle {
  getText: () => string;
  selection: () => { from: number; to: number } | null;
  /** Replaces the whole document as one undoable step. */
  replaceAll: (text: string) => void;
  applyTree: (edits: TextEdit[]) => void;
  history: (action: "undo" | "redo") => void;
  applyEdit: (edit: TextEdit, select?: boolean) => void;
  /** Re-measures after the editor was hidden (inactive tab) and shown again. */
  refresh: () => void;
  focus: () => void;
}

interface Props {
  onViewport:(v:[number,number])=>void;
  onMatches: (lines:number[]) => void;
  schema: string | null;
  indent: string;
  hint: string;
  phrases: Record<string, string>;
  ref: Ref<EditorHandle>;
  initialText: string;
  dialect: Dialect;
  diagnostics: DiagnosticInfo[];
  describe: (problem: string) => string;
  /** Position to bring into view; `nonce` makes repeated jumps to it work. */
  target: { line: number; column: number; nonce: number } | null;
  onChange: () => void;
  gitRanges: [number, number][];
  onCursor: (line: number, column: number) => void;
}

// Every colour is a design token, so the editor follows the theme switch
// without being rebuilt.
export const look = EditorView.theme({
  "&": { height: "100%", backgroundColor: "var(--bg)", color: "var(--text)", fontSize: "var(--editor-size)" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.55" },
  ".cm-content": { caretColor: "var(--text)" },
  ".cm-cursor": { borderLeftColor: "var(--text)" },
  ".git-lines": { width: "4px" },
  ".git-change": { borderLeft: "3px solid var(--accent)" },
  ".cm-gutters": { backgroundColor: "var(--bg)", color: "var(--muted)", border: "none" },
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--accent-soft) 40%, transparent)" },
  ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--text)" },
  ".cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground": {
    backgroundColor: "var(--selection)",
  },
  ".cm-matchingBracket, &.cm-focused .cm-matchingBracket": {
    backgroundColor: "var(--accent-soft)",
    outline: "1px solid var(--accent)",
  },
  ".cm-foldPlaceholder": { backgroundColor: "var(--panel)", border: "1px solid var(--border)", color: "var(--muted)" },
  ".cm-panels": { backgroundColor: "var(--panel)", color: "var(--text)", borderColor: "var(--border)" },
  ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--border)" },
  ".cm-textfield": { backgroundColor: "var(--bg)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-button": { backgroundImage: "none", backgroundColor: "var(--raised)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-tooltip": { backgroundColor: "var(--raised)", color: "var(--text)", border: "1px solid var(--border)" },
  ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--syn-number) 30%, transparent)" },
  ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: "color-mix(in srgb, var(--accent) 40%, transparent)" },
});

export const colours = HighlightStyle.define([
  { tag: tags.comment, color: "var(--muted)", fontStyle: "italic" },
  { tag: tags.propertyName, color: "var(--syn-key)" },
  { tag: tags.string, color: "var(--syn-string)" },
  { tag: tags.number, color: "var(--syn-number)" },
  { tag: [tags.bool, tags.null], color: "var(--syn-literal)" },
  { tag: [tags.separator, tags.squareBracket, tags.brace, tags.punctuation], color: "var(--syn-punct)" },
]);

// Rust owns diagnostics. This lexer only colours the extra tokens that
// the strict JSON highlighting grammar cannot represent.
const extendedLanguage = StreamLanguage.define({
  startState: () => ({ block: false, quote: "" }),
  token(stream, state) {
    if (state.block || (!state.quote && stream.match("/*"))) {
      state.block = !stream.skipTo("*/");
      if (state.block) stream.skipToEnd();
      else stream.match("*/");
      return "blockComment";
    }
    if (!state.quote) {
      if (stream.eatSpace()) return null;
      if (stream.match("//")) { stream.skipToEnd(); return "lineComment"; }
      state.quote = stream.eat(/['"]/) ?? "";
    }
    if (state.quote) {
      let escaped = false;
      while (!stream.eol()) {
        const c = stream.next();
        if (!escaped && c === state.quote) { state.quote = ""; break; }
        escaped = !escaped && c === "\\";
      }
      if (!escaped) state.quote = "";
      return stream.match(/^\s*:/, false) ? "propertyName" : "string";
    }
    if (stream.eat(/[{}\[\],:]/)) return "punctuation";
    stream.next();
    stream.eatWhile(/[^\s,\[\]{}:/]/);
    if (stream.match(/^\s*:/, false)) return "propertyName";
    return /^(true|false|null)$/.test(stream.current()) ? "bool" : "number";
  },
});

/** Editing surface for documents small enough to hold in the web view. */
export function Editor({ ref, schema, onViewport, onMatches, indent, hint, phrases, initialText, dialect, gitRanges, diagnostics, describe, target, onChange, onCursor }: Props) {
  const suggestions = useRef(new Compartment());
  const locale = useRef(new Compartment());
  const settings = useRef(new Compartment());
  const language = useRef(new Compartment());
  const changes = useRef(new Compartment());
  const host = useRef<HTMLDivElement | null>(null);
  const view = useRef<EditorView | null>(null);
  // Latest callbacks, so the editor is created once per document.
  const handlers = useRef({ onChange, onCursor });
  handlers.current = { onChange, onCursor };

  useEffect(() => {
    if (!host.current) return;
    let timer: number | undefined;
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: initialText,
        extensions: [
          basicSetup,
          locale.current.of(EditorState.phrases.of(phrases)),
          suggestions.current.of([]),
          settings.current.of([]),
          changes.current.of([]),
          language.current.of([]),
          look,
          syntaxHighlighting(colours),
          EditorView.updateListener.of((u) => {
            if (u.viewportChanged || u.geometryChanged || u.docChanged) {
              const {from,to} = u.view.viewport;
              onViewport([u.state.doc.lineAt(from).number-1,u.state.doc.lineAt(to).number-1]);
            }
            if (u.docChanged) handlers.current.onChange();
            if ((u.docChanged && searchPanelOpen(u.state)) || getSearchQuery(u.startState) !== getSearchQuery(u.state) || searchPanelOpen(u.startState) !== searchPanelOpen(u.state)) {
              window.clearTimeout(timer);
              timer = window.setTimeout(() => {
                const state = u.view.state;
                const query = getSearchQuery(state);
                const hits: number[] = [];
                if (searchPanelOpen(state) && query.valid) {
                  const cursor = query.getCursor(state);
                  while (hits.length < 500) {
                    const hit = cursor.next();
                    if (hit.done) break;
                    hits.push(state.doc.lineAt(hit.value.from).number - 1);
                  }
                }
                onMatches(hits);
              }, 150);
            }
            if (u.docChanged || u.selectionSet) {
              const head = u.state.selection.main.head;
              const line = u.state.doc.lineAt(head);
              handlers.current.onCursor(line.number - 1, head - line.from);
            }
          }),
        ],
      }),
    });
    view.current = v;
    return () => {
      window.clearTimeout(timer);
      v.destroy();
      view.current = null;
    };
    // The parent remounts this component (by key) for a new document.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    let stale = false;
    const set = (data?: Schema) => view.current?.dispatch({ effects: suggestions.current.reconfigure(data ? assistance(data) : []) });
    set();
    if (schema) invoke<Schema>("schema_source", {path: schema}).then(data => { if (!stale) set(data); }, () => {});
    return () => { stale = true; };
  }, [schema]);

  useEffect(() => {
    view.current?.dispatch({ effects: settings.current.reconfigure([indentUnit.of(indent || "  "), placeholder(hint)]) });
  }, [indent, hint]);

  useEffect(() => {
    const v = view.current;
    if (!v || v.state.facet(EditorState.phrases).includes(phrases)) return;
    // Search builds its labels when the panel mounts.
    const query = searchPanelOpen(v.state) ? getSearchQuery(v.state) : null;
    if (query) closeSearchPanel(v);
    v.dispatch({ effects: locale.current.reconfigure(EditorState.phrases.of(phrases)) });
    if (query) {
      openSearchPanel(v);
      v.dispatch({ effects: setSearchQuery.of(query) });
    }
  }, [phrases]);

  useEffect(() => {
    const grammar = dialect === "yaml" ? yaml() : dialect === "xml" ? xml() :
      dialect === "toml" ? StreamLanguage.define(toml) : dialect === "json" ? json() : extendedLanguage;
    view.current?.dispatch({ effects: language.current.reconfigure(grammar) });
  }, [dialect]);

  useEffect(() => {
    const v = view.current;
    if (!v) return;
    const marker = new class extends GutterMarker { elementClass = "git-change"; }();
    const extension = gutter({
      class: "git-lines",
      lineMarker(view, line) {
        const n = view.state.doc.lineAt(line.from).number - 1;
        let low = 0, high = gitRanges.length;
        while (low < high) {
          const mid = (low + high) >>> 1;
          if (gitRanges[mid][1] <= n) low = mid + 1;
          else high = mid;
        }
        return low < gitRanges.length && gitRanges[low][0] <= n ? marker : null;
      },
    });
    v.dispatch({ effects: changes.current.reconfigure(gitRanges.length ? extension : []) });
  }, [gitRanges]);

  useImperativeHandle(
    ref,
    () => ({
      getText: () => view.current?.state.doc.toString() ?? "",
      selection: () => {
        const range = view.current?.state.selection.main;
        return range && !range.empty ? { from: range.from, to: range.to } : null;
      },
      replaceAll: (text) => {
        const v = view.current;
        if (!v || v.state.doc.toString() === text) return;
        v.dispatch({ annotations: isolateHistory.of("full"), changes: { from: 0, to: v.state.doc.length, insert: text }, selection: { anchor: 0 } });
      },
      applyTree: (edits) => {
        const v = view.current;
        if (!v || !edits.length) return;
        v.dispatch({ changes: edits, annotations: isolateHistory.of("full"), selection: { anchor: edits[0].from } });
        v.focus();
      },
      history: (action) => {
        const v = view.current;
        if (!v) return;
        (action === "undo" ? undo : redo)(v);
        v.focus();
      },
      applyEdit: (edit, select) => {
        const v = view.current;
        if (!v || edit.to > v.state.doc.length) return;
        v.dispatch({
          changes: edit,
          annotations: isolateHistory.of("full"),
          selection: { anchor: edit.from, head: select ? edit.from + edit.insert.length : edit.from },
          effects: EditorView.scrollIntoView(edit.from, { y: "center" }),
        });
      },
      refresh: () => view.current?.requestMeasure(),
      focus: () => view.current?.focus(),
    }),
    [],
  );

  useEffect(() => {
    const v = view.current;
    if (!v) return;
    const doc = v.state.doc;
    const marks: Diagnostic[] = [];
    for (const d of diagnostics) {
      // Diagnostics can describe a slightly older text; skip what no longer fits.
      // An empty document is a blank page, not a mistake to underline.
      if (d.line >= doc.lines || d.problem === "emptyDocument") continue;
      const line = doc.line(d.line + 1);
      const from = Math.min(line.from + d.column, line.to);
      marks.push({ from, to: Math.min(from + 1, line.to), severity: d.node === null ? "error" : "warning", message: describe(d.problem) });
    }
    v.dispatch(setDiagnostics(v.state, marks));
  }, [diagnostics, describe]);

  useEffect(() => {
    const v = view.current;
    if (!v || !target || target.line >= v.state.doc.lines) return;
    const line = v.state.doc.line(target.line + 1);
    const pos = Math.min(line.from + target.column, line.to);
    v.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: "center" }) });
  }, [target]);

  return <div ref={host} className="selectable h-full overflow-hidden" />;
}
