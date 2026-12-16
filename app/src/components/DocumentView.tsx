import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { ArrowLeft, ArrowRight, Bookmark, Copy, ScanEye } from "lucide-react";
import {
  isSource,
  changeLarge,

  snapshotText,
  fetchPath,
  inspectValue,
  type Preview,
  nodeText,
  nodeRow,
  type HistoryAction,
  pathAt,
  pathFormats,
  setText,
  transform,
  setDialect,
  search,
  type ViewState,
  type Place,
  type Dialect,
  type SearchArea,
  treeEdit,
  type Crumb,
  type DocInfo,
  type PathFormats,
  type Row,
  type TransformKind,
  type TreeOp,
} from "../api";
import type { Strings } from "../i18n";
import { BulkPanel, type BulkTarget } from "./BulkPanel";
import { ValuePreview } from "./ValuePreview";
import { AddMember } from "./AddMember";
import { RepairPreview, type Proposal } from "./RepairPreview";
import { ContextMenu, type MenuEntry } from "./ContextMenu";
import { Editor, type EditorHandle } from "./Editor";
import { DataPanel } from "./DataPanel";
import { TextView } from "./TextView";
import { Layers, GitBranch } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { NativeRepair } from "./NativeRepair";
import { MiniMap } from "./MiniMap";
import { SourceTree, useProjection } from "./SourceTree";
import { TreeView, type EditRequest } from "./TreeView";
import type { ToastMessage } from "./ui";

/** Pause in typing after which the text is re-indexed. */
const SYNC_DELAY_MS = 200;

type Navigation = "navBack" | "navForward" | "pinPath" | "nextIssue";
export interface DocumentHandle {
  merge: (rev: number, op: TreeOp | string) => Promise<void>;
  bulk: (type: BulkTarget["type"]) => Promise<void>;
  navigate: (cmd: Navigation) => void;
  /** Current text, or null for a read-only document. */
  getText: () => string | null;
  /** Re-indexes any pending edit and resolves to the text that was indexed. */
  flush: () => Promise<string | null>;
  changeDialect: (dialect: Dialect) => Promise<void>;
  searchArea: () => SearchArea | null;
  run: (kind: TransformKind) => Promise<void>;
  /** Copies the path of the element under the cursor or selected in the tree. */
  copyPath: (format: keyof PathFormats) => Promise<void>;
  /** Moves the cursor (or the read-only view) to a position. */
  reveal: (line: number, column: number, node?: number) => void;
  restore: (source: DocInfo) => Promise<void>;
  inspect: () => Promise<void>;
  showPanel: (tool: "table" | "schema") => void;
  pending: () => boolean;
  focus: () => void;
}

interface Target {
  line: number;
  column: number;
  nonce: number;
}

interface Props {
  session: ViewState;
  persistView: () => void;
  openJson: (text: string) => void;
  ref: Ref<DocumentHandle>;
  /** Index state when the tab was opened; later states are reported through `onInfo`. */
  initialInfo: DocInfo;
  gitBase?: number;
  initialText: string | null;
  active: boolean;
  showTree: boolean;
  showText: boolean;
  onShowTree: () => void;
  t: Strings;
  notify: (text: string, tone?: ToastMessage["tone"]) => void;
  onInfo: (info: DocInfo, text: string | null) => void;
  /** The text was changed by the user. */
  onEdited: () => void;
  indentation: string;
}

/** One open document: path bar, text and tree, kept mounted while its tab exists. */
export function DocumentView({ session, persistView, openJson, ref, initialInfo, gitBase, initialText, active, showTree, showText, onShowTree, t, notify, onInfo, onEdited, indentation }: Props) {
  const docId = initialInfo.id;
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [info, setInfo] = useState(initialInfo);
  const [revealNode, setRevealNode] = useState<{ id: number; passive?: boolean } | null>(null);
  const [tool, setTool] = useState<"table" | "schema" | null>(null);
  const [schema, setSchema] = useState<string | null>(session.schema ?? null);
  const changing = useRef(false);
  const report = useCallback((message: string) => notify(message, "danger"), [notify]);
  const [batch, setBatch] = useState<BulkTarget | null>(null);
  const [preview, setPreview] = useState<(Preview & { node: number; revision: number }) | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [crumbs, setCrumbs] = useState<Crumb[]>([]);
  const [target, setTarget] = useState<Target | null>(() => session.cursor ? { ...session.cursor, nonce: 0 } : null);
  const [changingType,setChangingType] = useState<Row | null>(null);
  const [adding, setAdding] = useState<Row | null>(null);
  const [menu, setMenu] = useState<{ row: Row; nodes: number[]; x: number; y: number } | null>(null);
  const revision = useRef(info.revision);
  revision.current = info.revision;
  const jumpToNode = useCallback(async (node: number, rev: number) => {
    const row = await nodeRow(docId, rev, node);
    if (stale.current || rev !== revision.current) return;
    setSelected(node);
    setRevealNode({ id: node });
    setTarget({ line: row.line, column: row.column, nonce: Date.now() });
    setCrumbs(await fetchPath(docId, node));
  }, [docId]);
  const [editRequest, setEditRequest] = useState<EditRequest | null>(null);

  const editor = useRef<EditorHandle | null>(null);
  const syncTimer = useRef<number | undefined>(undefined);
  /** Number of the newest text sent for indexing; older answers are dropped. */
  const syncSeq = useRef(0);
  const indexQueue = useRef(Promise.resolve());
  /** True while the index in Rust is older than the text in the editor. */
  const stale = useRef(false);
  const cursor = useRef(session.cursor ?? { line: 0, column: 0 });
  const [place, setPlace] = useState(cursor.current);
  const [pins, setPins] = useState(session.pins ?? []);
  const past = useRef<Place[]>([]);
  const future = useRef<Place[]>([]);
  const track = useCallback((line: number, column: number, replay = false) => {
    const prev = cursor.current;
    if (!replay && (prev.line !== line || Math.abs(prev.column - column) > 4)) {
      past.current = [...past.current.slice(-99), prev];
      future.current = [];
    }
    cursor.current = session.cursor = { line, column };
    setPlace(cursor.current);
  }, [session]);
  const pathRequest = useRef(0);
  const editable = info.editable && initialText !== null;

  const source = isSource(info.dialect) ? info.dialect : null;
  const projection = useProjection(info, editable ? source : null, () => editor.current?.getText(),
    (next, text) => {
      if (revision.current !== next.revision || stale.current) return;
      setInfo(next);
      onInfo(next, text);
    }, t);
  const [matches,setMatches] = useState<number[]>([]);
  const [gitRanges, setGitRanges] = useState<[number, number][]>([]);
  const [viewport,setViewport] = useState<[number,number]>([0,0]);
  const [expandedMap,setExpandedMap] = useState(session.map ?? true);
  const [nativeRepair,setNativeRepair] = useState<number>();
  const [watchGit,setWatchGit] = useState(session.watchGit ?? false);
  useEffect(() => {
    if (gitBase !== undefined) setWatchGit(true);
  },[gitBase]);
  useEffect(() => {
    setGitRanges([]);
    if (!active || !watchGit || !initialInfo.path) return;
    let cancelled = false, running = false, known:string | null = null;
    const update = async () => {
      if (running || cancelled || document.hidden) return;
      running = true;
      try {
        const response = await invoke<[string,[number,number][]] | null>("git_ranges",{doc:docId,revision:info.revision,known});
        if (!cancelled && response) { known=response[0]; setGitRanges(response[1]); }
      } catch (e) {
        if (!cancelled && e === "gitUnavailable") { setWatchGit(false); session.watchGit=false; report(t.gitUnavailable); }
      } finally { running=false; }
    };
    const timer=window.setTimeout(update,350);
    const interval=window.setInterval(update,5000);
    window.addEventListener("focus",update);
    return () => { cancelled=true; window.clearTimeout(timer); window.clearInterval(interval); window.removeEventListener("focus",update); };
  },[active,docId,initialInfo.path,info.revision,watchGit,session,report,t]);

  useEffect(() => () => window.clearTimeout(syncTimer.current), []);
  // A hidden editor cannot measure itself; do it when the tab is shown.
  useEffect(() => {
    if (!active) return;
    editor.current?.refresh();
    // Typing should work right after a tab is opened or switched to.
    const frame = requestAnimationFrame(() => editor.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [active, showTree, showText]);

  const refreshCrumbs = useCallback(() => {
    if (stale.current) return;
    const seq = syncSeq.current;
    const request = ++pathRequest.current;
    pathAt(docId, cursor.current.line, cursor.current.column).then(
      (path) => {
        if (request !== pathRequest.current || seq !== syncSeq.current || stale.current) return;
        setCrumbs(path);
        const id = path[path.length - 1]?.id ?? null;
        setSelected(id);
        if (id !== null) setRevealNode((prev) => prev?.id === id ? prev : { id, passive: true });
      },
      () => {},
    );
  }, [docId]);

  /** Sends the text to Rust for indexing; resolves once the index matches it. */
  const sync = useCallback(
    async (text: string, focus?: number | null) => {
      window.clearTimeout(syncTimer.current);
      const seq = ++syncSeq.current;
      const job = indexQueue.current.then(() => setText(docId, text));
      indexQueue.current = job.then(() => {}, () => {});
      const next = await job;
      if (seq !== syncSeq.current) return;
      stale.current = false;
      revision.current = next.revision;
      setMenu(null);
      setInfo(next);
      onInfo(next, text);
      setRevealNode(null);
      setEditRequest(null);
      setSelected(null);
      if (focus != null) void jumpToNode(focus, next.revision).catch(() => {});
      else refreshCrumbs();
    },
    [docId, onInfo, refreshCrumbs, jumpToNode],
  );

  // Show where the cursor is as soon as the document opens.
  useEffect(refreshCrumbs, [refreshCrumbs]);

  const onChange = useCallback(
    () => {
      ++syncSeq.current;
      stale.current = true;
      onEdited();
      window.clearTimeout(syncTimer.current);
      syncTimer.current = window.setTimeout(() => {
        if (editor.current) void sync(editor.current.getText()).catch((e) => report(String(e)));
      }, SYNC_DELAY_MS);
    },
    [onEdited, sync, report],
  );

  const onCursor = useCallback(
    (line: number, column: number) => {
      track(line, column);
      refreshCrumbs();
    },
    [refreshCrumbs, track],
  );

  const flush = useCallback(async () => {
    if (changing.current) throw new Error(t.pending);
    if (!editable || !editor.current) return null;
    const text = editor.current.getText();
    if (stale.current) await sync(text);
    return text;
  }, [editable, sync, t]);

  const changeDialect = useCallback(async (dialect: Dialect) => {
    if (dialect === info.dialect) return;
    try {
      const text = await flush();
      if (stale.current || changing.current) throw "treeBusy";
      changing.current = true;
      try {
        const seq = ++syncSeq.current;
        const job = indexQueue.current.then(() => setDialect(docId, revision.current, dialect));
        indexQueue.current = job.then(() => {}, () => {});
        const next = await job;
        if (seq !== syncSeq.current) return; // A queued text edit will publish the new mode.
        revision.current = next.revision;
        setInfo(next);
        onInfo(next, text);
        setSelected(null);
        setMenu(null);
        setRevealNode(null);
        setEditRequest(null);
        setTool(null);
        setCrumbs([]);
        refreshCrumbs();
      } finally { changing.current = false; }
    } catch (e) { report(t.treeErrors[String(e)] ?? String(e)); }
  }, [docId, info.dialect, flush, onInfo, refreshCrumbs, report, t]);

  const searchArea = useCallback((): SearchArea | null => {
    const range = editor.current?.selection();
    if (range && editor.current) {
      // The core indexes UTF-8 bytes. Convert only once when opening the panel.
      const text = editor.current.getText();
      const encoder = new TextEncoder();
      const start = encoder.encode(text.slice(0, range.from)).length;
      return { selection: [start, start + encoder.encode(text.slice(range.from, range.to)).length] };
    }
    return selected === null ? null : { node: selected };
  }, [selected]);

  const changeNative = useCallback(async (op: TreeOp | null, snapshot: number | null, direction?: HistoryAction) => {
    if (changing.current || stale.current) throw new Error(t.pending);
    changing.current = true;
    try {
      const next = await changeLarge(docId, info.revision, op, snapshot, direction);
      revision.current = next.revision;
      setMenu(null);
      setInfo(next);
      onInfo(next, null);
      setSelected(null);
      setEditRequest(null);
      setRevealNode(null);
      setCrumbs([]);
      if (next.focus !== null) void jumpToNode(next.focus, next.revision).catch(() => {});
    } finally { changing.current = false; }
  }, [docId, info.revision, onInfo, jumpToNode, t]);

  const run = useCallback(
    async (kind: TransformKind) => {
      let indent = ({ "2": "  ", "4": "    ", tab: "\t" } as Record<string, string>)[indentation];
      if (!editable || !editor.current) {
        if (info.treeEditable && kind === "repair") setNativeRepair(info.revision);
        if (info.treeEditable && kind !== "repair") {
          try { await changeNative({op:"layout",minify:kind === "minify",indent},null); }
          catch (e) {
            if (e === "noEdit") notify(t.noEdit);
            else report(e === "largeOutput" ? t.largeOutput : t.treeErrors[String(e)] ?? String(e));
          }
        }
        return;
      }
      const text = editor.current.getText();
      const range = kind === "repair" ? null : editor.current.selection();
      let source = text;
      let prefix = "";
      let from = 0;

      if (range) {
        const selected = text.slice(range.from, range.to);
        source = selected.trim();
        if (!source) return notify(t.selectionError, "danger");
        from = range.from + selected.indexOf(source);
        const start = text.lastIndexOf("\n", from - 1) + 1;
        prefix = text.slice(start, from).match(/^[ \t]*/)?.[0] ?? "";
        if (!indent) {
          const lead = text.match(/\n([ \t]+)[^ \t\n]/)?.[1];
          indent = lead?.startsWith("\t") ? "\t" : " ".repeat(Math.min(lead?.length ?? 2, 8));
        }
      }
      try {
        const result = await transform(source, kind, indent, prefix, info.dialect);
        if (!editor.current || editor.current.getText() !== text) return;
        if (kind === "repair") {
          if (result.text !== text) setProposal({ ...result, original: text });
          else notify(result.remaining ? t.repaired(0, result.remaining) : t.nothingToRepair);
          return;
        }
        if (range) {
          if (source !== result.text) editor.current.applyEdit({ from, to: from + source.length, insert: result.text }, true);
        } else editor.current.replaceAll(result.text);
      } catch (e) {
        const message = String(e);
        notify(message === "invalid" ? (range ? t.selectionError : t.fixFirst) :
          message === "tooLarge" ? t.tooLarge : message, "danger");
      }
      editor.current?.focus();
    },
    [editable, indentation, info.dialect, notify, t, info.treeEditable, info.revision, changeNative, report],
  );

  const finishRepair = (apply: boolean) => {
    setProposal(null);
    if (apply && proposal) {
      if (editor.current?.getText() !== proposal.original) return notify(t.pending, "danger");
      editor.current.replaceAll(proposal.text);
      notify(t.repaired(proposal.fixed, proposal.remaining), proposal.remaining ? "danger" : "ok");
    }
    requestAnimationFrame(() => editor.current?.focus());
  };

  const copy = useCallback(
    async (text: Promise<string>) => {
      try {
        await writeText(await text);
        notify(t.copied, "ok");
      } catch (e) {
        notify(String(e), "danger");
      }
    },
    [notify, t],
  );

  const copyPathOf = useCallback(
    (node: number, format: keyof PathFormats) => copy(pathFormats(docId, node).then((p) => p[format])),
    [copy, docId],
  );

  const copyPath = useCallback(
    async (format: keyof PathFormats) => {
      const node = selected ?? crumbs[crumbs.length - 1]?.id;
      if (node !== undefined && !stale.current) await copyPathOf(node, format);
    },
    [copyPathOf, crumbs, selected],
  );

  const reveal = useCallback((line: number, column: number, node?: number) => {
    track(line, column);
    setTarget({ line, column, nonce: Date.now() });
    if (node !== undefined) {
      onShowTree();
      setSelected(node);
      setRevealNode({ id: node });
      if (!editable) fetchPath(docId, node).then(setCrumbs, () => setCrumbs([]));
    }
  }, [docId, editable, onShowTree, track]);

  useEffect(() => {
    if (!active || source) return;
    const switchPane = (e: KeyboardEvent) => {
      if (e.key !== "F6" || e.altKey || e.ctrlKey || e.metaKey ||
        document.querySelector('dialog[open], [aria-modal="true"], [role="menu"]')) return;
      e.preventDefault();
      const tree = () => document.getElementById("tree-"+docId);
      if (tree()?.contains(document.activeElement) && editable && showText) editor.current?.focus();
      else {
        if (!showTree) onShowTree();
        requestAnimationFrame(() => tree()?.focus());
      }
    };
    window.addEventListener("keydown",switchPane);
    return () => window.removeEventListener("keydown",switchPane);
  },[active, docId, editable, onShowTree, showText, showTree, source]);

  const history = useCallback((direction: HistoryAction) => {
    if (editable) editor.current?.history(direction);
    else if (direction === "undo" ? info.canUndo : info.canRedo) {
      void changeNative(null, null, direction).catch((e) => report(t.treeErrors[String(e)] ?? String(e)));
    }
  }, [changeNative, editable, info.canUndo, info.canRedo, report, t]);

  useEffect(() => {
    if (!active || !info.treeEditable) return;
    const intercept = (e: KeyboardEvent | InputEvent) => {
      if (document.querySelector('dialog[open], [role="alertdialog"], [role="dialog"]')) return;
      if (e.target instanceof Element && e.target.closest('input,textarea,[contenteditable="true"]')) return;
      if (e instanceof KeyboardEvent) {
        if (!e.metaKey || e.altKey || e.key.toLowerCase() !== "z") return;
      } else if (e.inputType !== "historyUndo" && e.inputType !== "historyRedo") return;
      e.preventDefault();
      history((e instanceof KeyboardEvent ? e.shiftKey : e.inputType === "historyRedo") ? "redo" : "undo");
    };
    window.addEventListener("keydown", intercept, true);
    window.addEventListener("beforeinput", intercept, true);
    return () => {
      window.removeEventListener("keydown", intercept, true);
      window.removeEventListener("beforeinput", intercept, true);
    };
  }, [active, history, info.treeEditable]);

  const restore = useCallback(async (source: DocInfo) => {
    if (editable && source.bytes <= 20 * 1024 * 1024) {
      const before = editor.current?.getText();
      const text = await snapshotText(source.id);
      if (!editor.current || editor.current.getText() !== before) throw new Error(t.treeBusy);
      editor.current.replaceAll(text);
      editor.current.focus();
    } else {
      await changeNative(null, source.id);
    }
  }, [changeNative, editable, t]);

  const inspect = useCallback(async (requested?: number) => {
    try {
      if (requested !== undefined && (stale.current || revision.current !== info.revision)) throw "treeBusy";
      await flush();
      const rev = revision.current;
      const path = requested === undefined && editable
        ? await pathAt(docId, cursor.current.line, cursor.current.column) : crumbs;
      const node = requested ?? path[path.length - 1]?.id ?? selected;
      if (node === null) throw "selectValue";
      const result = await inspectValue(docId, rev, node);
      if (rev !== revision.current || stale.current) throw "treeBusy";
      setPreview({ ...result, node, revision: rev });
    } catch (e) {
      report(e === "previewLimit" ? t.previewLimit : e === "selectValue" ? t.selectValue : t.treeBusy);
    }
  }, [crumbs, docId, editable, flush, info.revision, report, selected, t]);

  const follow = useCallback(async (path: string) => {
    await flush();
    const res = await search(docId, path, "auto", null);
    const hit = res.hits[0];
    if (!hit) return report(t.missingPath);
    reveal(hit.line, hit.column, hit.id);
  }, [docId, flush, report, reveal, t]);

  const navigate = useCallback((cmd: Navigation) => {
    if (cmd === "pinPath") {
      const id = selected ?? crumbs[crumbs.length - 1]?.id;
      if (id == null || stale.current) return;
      void pathFormats(docId, id).then(({ jsonPath }) => {
        session.pins = pins.includes(jsonPath) ? pins.filter((p) => p !== jsonPath) : [...pins, jsonPath];
        setPins(session.pins);
        persistView();
      }, () => report(t.treeBusy));
    } else if (cmd === "nextIssue") {
      const p = cursor.current;
      const d = info.diagnostics.find((v) => v.line > p.line || (v.line === p.line && v.column > p.column)) ?? info.diagnostics[0];
      if (d) reveal(d.line, d.column, d.node ?? undefined);
    } else {
      const [from, to] = cmd === "navBack" ? [past.current, future.current] : [future.current, past.current];
      const next = from.pop();
      if (!next) return;
      to.push(cursor.current);
      track(next.line, next.column, true);
      setTarget({ ...next, nonce: Date.now() });
      refreshCrumbs();
    }
  }, [crumbs, selected, docId, pins, persistView, session, report, t, info.diagnostics, reveal, track, refreshCrumbs]);

  const bulk = useCallback(async (type: BulkTarget["type"], requested?: number) => {
    try {
      await flush();
      const rev = revision.current;
      const area = searchArea();
      let row = await nodeRow(docId, rev, requested ?? selected ?? 0);
      if (row.childCount === null && row.parent !== null) row = await nodeRow(docId, rev, row.parent);
      if (type === "organize" && row.childCount === null) return report(t.treeErrors.invalidTarget);
      const path = (await pathFormats(docId, row.id)).jsonPath;
      if (stale.current || rev !== revision.current) throw "treeBusy";
      setBatch({ type, row, path, revision: rev, selection: area && "selection" in area ? area.selection : undefined });
    } catch { report(t.treeBusy); }
  }, [docId, flush, report, searchArea, selected, t]);

  const select = useCallback(
    (row: Row) => {
      track(row.line, row.column);
      setSelected(row.id);
      setTarget({ line: row.line, column: row.column, nonce: Date.now() });
      // In the editor the cursor move updates the path; the read-only view has no cursor.
      if (!editable) fetchPath(docId, row.id).then(setCrumbs, () => setCrumbs([]));
    },
    [docId, editable, track],
  );

  const submitTreeOp = useCallback(async (op: TreeOp) => {
    if (!info.treeEditable || stale.current || changing.current || info.revision !== revision.current) throw "treeBusy";
    if (!editable) return changeNative(op, null);
    changing.current = true;
    try {
      const seq = syncSeq.current;
      const { edits, focus } = await treeEdit(docId, info.revision, op);
      if (!editor.current || stale.current || seq !== syncSeq.current) throw "treeBusy";
      editor.current.applyTree(edits);
      await sync(editor.current.getText(), focus);
    } finally { changing.current = false; }
  }, [docId, editable, info.revision, info.treeEditable, changeNative, sync]);

  useImperativeHandle(
    ref,
    () => ({
      getText: () => (editable ? (editor.current?.getText() ?? null) : null),
      flush,
      changeDialect,
      merge: async (rev, op) => {
        if (stale.current || rev !== revision.current || changing.current) throw "treeBusy";
        if (typeof op !== "string") return submitTreeOp(op);
        if (!editable || !editor.current) throw "mergeConflict";
        editor.current.replaceAll(op);
        await flush();
      },
      searchArea,
      run,
      copyPath,
      reveal,
      restore,
      inspect,
      bulk,
      navigate,
      showPanel: setTool,
      pending: () => changing.current,
      focus: () => editor.current?.focus(),
    }),
    [copyPath, editable, flush, changeDialect, searchArea, run, reveal, restore, inspect, navigate, bulk, submitTreeOp],
  );

  const applyTreeOp = useCallback((op: TreeOp) => {
    void submitTreeOp(op).catch((e) => report(t.treeErrors[String(e)] ?? String(e)));
  }, [submitTreeOp, report, t]);

  const menuEntries = useMemo((): MenuEntry[] => {
    if (!menu) return [];
    const { row, nodes } = menu;
    const moves: MenuEntry[] = [
      { label: t.moveUp, run: () => applyTreeOp({ op: "move", nodes, placement: "up" }) },
      { label: t.moveDown, run: () => applyTreeOp({ op: "move", nodes, placement: "down" }) },
    ];
    if (nodes.length > 1 && info.treeEditable) return [
      ...moves, "separator",
      { label: t.removeGroup(nodes.length), danger: true, run: () => applyTreeOp({ op: "remove", nodes }) },
    ];
    const isRoot = row.label === null;
    const ask = (field: "value" | "key") => () => setEditRequest({ id: row.id, field, nonce: Date.now() });
    const formats: [keyof PathFormats, string][] = [
      ["jsonPath", "JSONPath"],
      ["jq", "jq"],
      ["pointer", "JSON Pointer"],
      ["js", "JavaScript"],
    ];
    return [
      ...(info.treeEditable && row.childCount !== null ? [
        { label: row.kind === "object" ? t.addField : t.addItem, run: () => setAdding(row) }
      ] : []),
      ...(info.treeEditable && row.childCount !== null ? [{label: t.organize, run: () => void bulk("organize", row.id)}] : []),
      ...(info.treeEditable && !isRoot ? moves : []),
      { label: t.editValue, run: ask("value"), disabled: !info.treeEditable || row.childCount !== null },
      { label: t.changeType, run: () => setChangingType(row), disabled: !info.treeEditable },
      { label: t.renameKey, run: ask("key"), disabled: !info.treeEditable || !row.hasKey },
      { label: t.duplicate, run: () => void applyTreeOp({ op: "duplicate", node: row.id }), disabled: !info.treeEditable || isRoot },
      { label: t.remove, run: () => void applyTreeOp({ op: "remove", nodes: [row.id] }), disabled: !info.treeEditable || isRoot, danger: true },
      "separator",
      { label: t.inspect, run: () => void inspect(row.id), disabled: row.kind !== "string" && row.kind !== "number" },
      { label: t.copyValue, run: () => void copy(nodeText(docId, row.id)) },
      ...formats.map(([key, name]): MenuEntry => ({ label: t.copyPathAs(name), run: () => void copyPathOf(row.id, key) })),
    ];
  }, [applyTreeOp, copy, copyPathOf, docId, info.treeEditable, menu, t, inspect, bulk]);

  const describe = useCallback((problem: string) => t.problem[problem] ?? problem, [t]);
  const problemLines = useMemo(() => new Set(info.diagnostics.map((d) => d.line)), [info]);

  return (
    <div className={`h-full flex-col ${active ? "flex" : "hidden"}`}>
      <nav className="flex h-7 shrink-0 items-center overflow-hidden border-b border-border px-3 font-mono text-[12px] whitespace-nowrap text-muted">
        {(["navBack", "navForward", "pinPath"] as const).map((cmd, i) => {
          const Icon = [ArrowLeft, ArrowRight, Bookmark][i];
          return <button key={cmd} type="button" className="mr-1 rounded p-1 hover:bg-raised hover:text-text disabled:opacity-30"
            aria-label={t[cmd]} data-shortcut={["⌘[", "⌘]", "⇧⌘B"][i]} onClick={() => navigate(cmd)}
            disabled={i === 0 ? !past.current.length : i === 1 ? !future.current.length : !crumbs.length}>
            <Icon size={13} />
          </button>;
        })}
        {!!pins.length && <select aria-label={t.pins} data-tip={t.pins} value="" className="mr-2 max-w-36 rounded bg-panel text-xs"
          onChange={(e) => void follow(e.target.value).catch(() => report(t.missingPath))}>
          <option value="" disabled>{t.pins} ({pins.length})</option>
          {pins.map((p) => <option key={p}>{p}</option>)}
        </select>}
        <div className="min-w-0 flex-1 overflow-x-auto">
          {crumbs.length > 32 && "… "}
          {crumbs.slice(-32).map((c, i) => (
            <span key={`${c.id}-${i}`}>
              {i > 0 && <span className="px-1.5">›</span>}
              <button type="button" className={i === Math.min(crumbs.length, 32) - 1 ? "text-text hover:underline" : "hover:text-accent hover:underline"}
                data-tip={t.jumpTo} onContextMenu={(e) => { e.preventDefault(); void copyPathOf(c.id, "jsonPath"); }} onClick={() => {
                  if (stale.current) return;
                  void jumpToNode(c.id, info.revision).catch(() => report(t.treeBusy));
                }}>{c.label || '""'}</button>
            </span>
          ))}
        </div>
        {initialInfo.path && <button aria-pressed={watchGit} aria-label={t.gitMarks} className="rounded p-1 hover:bg-raised aria-pressed:text-accent"
          onClick={()=>{session.watchGit=!watchGit; setWatchGit(!watchGit); persistView();}}><GitBranch size={13}/></button>}
        {showText && <button aria-pressed={expandedMap} aria-label={t.showMap} className="rounded p-1 hover:bg-raised aria-pressed:text-accent"
          onClick={()=>{session.map=!expandedMap; setExpandedMap(!expandedMap);persistView();}}><Layers size={13}/></button>}
        <span className="ml-1" data-tip={t.cursorAt}>{place.line + 1}:{place.column + 1}</span>
        {!source && <button type="button" aria-label={t.inspect} data-shortcut="⇧⌘I" data-tip={t.inspectTip}
          className="ml-2 rounded p-1 hover:bg-raised hover:text-text" onClick={() => void inspect()}>
          <ScanEye size={14} />
        </button>}
        {crumbs.length > 0 && (
          <button type="button" aria-label={t.copyPath} className="ml-2 rounded p-1 hover:bg-raised hover:text-text" onClick={() => void copyPath("jsonPath")}>
            <Copy size={12} />
          </button>
        )}
      </nav>
      <div className={`grid min-h-0 flex-1 grid-rows-[minmax(0,1fr)] ${showTree && (!source || editable) && showText ? "grid-cols-[minmax(0,3fr)_minmax(0,2fr)]" : "grid-cols-1"}`}>
        <div className={showText || (source && !editable) ? "relative min-h-0 min-w-0 "+(expandedMap?"pr-16":"pr-2") : "hidden"}>
        {editable ? (
          <Editor
            hint={t.emptyDraft}
            phrases={t.editorPhrases}
            indent={indentation === "auto" ? info.indent : indentation === "tab" ? "\t" : " ".repeat(Number(indentation))}
            dialect={info.dialect}
            ref={editor}
            initialText={initialText}
            onViewport={setViewport}
            onMatches={setMatches}
            schema={source ? null : schema}
            gitRanges={gitRanges}
            diagnostics={info.diagnostics}
            describe={describe}
            target={target}
            onChange={onChange}
            onCursor={onCursor}
          />
        ) : (
          <TextView onViewport={setViewport} wraps={info.wraps} git={gitRanges} doc={docId} revision={info.revision} lineCount={info.lineCount} problemLines={problemLines} target={target} />
        )}
          {matches.length > 0 && <span className="pointer-events-none absolute right-5 top-1 z-10 rounded bg-raised px-2 py-1 font-mono text-xs text-muted shadow-sm">
            {t.results(matches.length, matches.length)}{matches.length === 500 ? "+" : ""}
          </span>}
          {active && showText && <MiniMap info={info} viewport={viewport} t={t} matches={matches} git={gitRanges} reveal={reveal} expanded={expandedMap}/>}
        </div>
        {showTree && source && editable && <div className="min-w-0 border-l border-border">
          {projection ? <SourceTree key={projection.info.id} projection={projection} session={session} t={t} open={openJson} report={report}/>
            : <p className="selectable p-4 text-xs text-muted">{info.diagnostics[0]?.problem ?? t.checking}</p>}
        </div>}
        {showTree && !source && (
          <div className="min-w-0 border-l border-border">
            {info.root && (
              <TreeView
                session={session}
                doc={docId}
                reveal={revealNode}
                onError={report}
                rev={info.revision}
                editable={info.treeEditable}
                selected={selected}
                editRequest={editRequest}
                onSelect={select}
                onMenu={(row, nodes, x, y) => setMenu({ row, nodes, x, y })}
                onAdd={setAdding}
                history={!editable && info.treeEditable ? { undo: info.canUndo, redo: info.canRedo, run: history } : null}
                onEdit={(op) => void applyTreeOp(op)}
                t={t}
              />
            )}
          </div>
        )}
      </div>
      {batch && active && <BulkPanel target={batch} doc={docId} t={t} close={() => setBatch(null)}
        apply={async (operation) => {
          if (batch.revision !== revision.current) throw "treeBusy";
          await submitTreeOp({ op: "bulk", operation });
        }} />}
      {changingType && active && <AddMember replace row={changingType} submit={submitTreeOp} t={t} close={() => setChangingType(null)} />}
      {adding && active && <AddMember row={adding} submit={submitTreeOp} t={t} close={() => {
        setAdding(null);
        requestAnimationFrame(() => editor.current?.focus());
      }} />}
      {nativeRepair !== undefined && active && <NativeRepair doc={docId} revision={nativeRepair} t={t} close={()=>setNativeRepair(undefined)}
        apply={async()=>{ if (revision.current !== nativeRepair) throw "treeBusy"; await changeNative({op:"repair"},null); }}/>}
      {proposal && active && <RepairPreview proposal={proposal} t={t} finish={finishRepair} />}
      {tool && active && (
        <DataPanel key={tool} doc={docId} selected={selected ?? crumbs[crumbs.length - 1]?.id ?? null}
          tool={tool} schema={schema} onSchema={path => { session.schema = path; setSchema(path); persistView(); }} onClose={() => setTool(null)} t={t}
          onPick={(row) => { setTool(null); reveal(row.line, row.column, row.id); }} />
      )}
      {preview && active && <ValuePreview t={t} data={preview} writeBack={info.treeEditable && preview.revision === info.revision ? async (value) => {
        if (revision.current !== preview.revision) throw "treeBusy";
        await submitTreeOp({ op: "setValue", node: preview.node, text: JSON.stringify(value) });
      } : undefined} close={() => setPreview(null)} openJson={openJson} />}
      {menu && <ContextMenu x={menu.x} y={menu.y} entries={menuEntries} onClose={() => setMenu(null)} />}
    </div>
  );
}
