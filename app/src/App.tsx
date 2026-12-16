import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { checkpointDelay, checkpointWriter } from "./checkpoint";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  AlignLeft,
  Command as CommandIcon,
  FilePlus,
  FileCheck2,
  Table2,
  PanelLeft,
  FolderOpen,
  Languages,
  Info,
  Minimize2,
  Monitor,
  Moon,
  PanelRight,
  Plus,
  Save,
  Search,
  GitCompareArrows,
  Sun,
  Wrench,
  X,
} from "lucide-react";
import {
  closeDocument,
  extract,
  listVersions,
  openVersion,
  openDisk,
  openGit,
  type Version,
  initialPath,
  loadSession,
  newDocument,
  openDocument,
  saveDocument,
  saveSession,
  installUpdate,
  setMenuLanguage,
  type DocInfo,
  type ViewState,
  takeFiles,
  type Dialect,
  type SearchArea,
  dialectNames,
  isSource,
  type Opened,
  type PathFormats,
  type TransformKind,
} from "./api";
import { CommandPalette, type Command } from "./components/CommandPalette";
import { DocumentView, type DocumentHandle } from "./components/DocumentView";
import { About } from "./components/About";
import { PageReader } from "./components/PageReader";
import { SearchPanel } from "./components/SearchPanel";
import { ComparePanel } from "./components/ComparePanel";
import { Tooltips } from "./components/Tooltips";
import { Button, ConfirmDialog, Divider, Toast, type ToastMessage } from "./components/ui";
import { formatBytes, loadLang, saveLang, strings, type Lang } from "./i18n";
import { applyTheme, loadTheme, watchSystemTheme, type Theme } from "./theme";

import type { Operation } from "./components/Exchange";
const Exchange = lazy(() => import("./components/Exchange"));
const conversions: Operation[] = ["jq","schemaGen","typescript","swift","yamlOut"];
const imports: Operation[] = ["url","csv","yaml","toml","xml"];

const THEMES: Theme[] = ["system", "light", "dark"];
const ICON = 14;
const JSON_FILTER = [{ name: "JSON", extensions: ["json", "jsonc", "json5", "jsonl", "ndjson", "geojson", "txt"] }];


interface Tab {
  view: ViewState;
  /** Document id in the Rust state. */
  id: number;
  path: string | null;
  /** Number shown for a document that has never been saved. */
  untitled: number;
  scratch?: string;
  /** Fixed name for a document opened from the version history. */
  label?: string;
  snapshotKey?: string;
  gitPath?: string;
  treeOnly: boolean;
  dirty: boolean;
  info: DocInfo;
  initialText: string | null;
  /** Saved CodeMirror text or a Rust history state for a large document. */
  saved: string | number | null;
}

interface SessionTab {
  scratch?: string;
  view?: ViewState;
  dialect?: Dialect;
  path: string | null;
  /** Unsaved text; null when the file on disk is current. */
  text: string | null;
  draftId?: number;
  baseline?: string;
  large?: number;
  draft?: string;
}

interface Session {
  version: 1;
  active: number;
  tabs: SessionTab[];
}

const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;

export default function App() {
  const [lang, setLang] = useState<Lang>(loadLang);
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [tabs, setTabs] = useState<Tab[]>([]);
  const [activeId, setActiveId] = useState<number | null>(null);
  const [showTree, setShowTree] = useState(() => localStorage.getItem("tree") !== "hidden");
  useEffect(() => localStorage.setItem("tree", showTree ? "shown" : "hidden"), [showTree]);
  const [restore, setRestore] = useState<{ target: Tab; source: Tab } | null>(null);
  const [paged, setPaged] = useState<string | null>(null);
  const [progress, setProgress] = useState(0);
  const loading = useRef<string | null>(null);
  const [previewPath, setPreviewPath] = useState<string | null>(null);
  useEffect(() => {
    const stop = listen<[string, number]>("file-progress", ({payload: [path, percent]}) => {
      if (loading.current === path) setProgress(percent);
    });
    return () => { void stop.then(off => off()); };
  }, []);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [recent, setRecent] = useState<string[]>(() => {
    try { return JSON.parse(localStorage.getItem("recent") ?? "[]"); } catch { return []; }
  });
  const remember = useCallback((path: string) => setRecent((old) => [path, ...old.filter((s) => s !== path)].slice(0, 15)), []);
  useEffect(() => localStorage.setItem("recent", JSON.stringify(recent)), [recent]);
  const [font, setFont] = useState(() => localStorage.getItem("font") ?? "Menlo");
  const [size, setSize] = useState(() => Number(localStorage.getItem("fontSize") ?? 13));
  useEffect(() => {
    localStorage.setItem("font", font);
    localStorage.setItem("fontSize", String(size));
    document.documentElement.style.setProperty("--mono", '"' + font + '", monospace');
    document.documentElement.style.setProperty("--editor-size", size + "px");
  }, [font, size]);
  const [about, setAbout] = useState<"info" | "updates" | null>(null);
  const [importPath, setImportPath] = useState<string>();
  const [exchange, setExchange] = useState<Operation | null>(null);
  const [palette, setPalette] = useState(false);
  const [searchArea, setSearchArea] = useState<SearchArea | null>(null);
  const [searching, setSearching] = useState(false);
  const [comparing, setComparing] = useState(false);
  const [versions, setVersions] = useState<Version[]>([]);
  const [closing, setClosing] = useState<number | null>(null);
  const [issues, setIssues] = useState(false);
  const [conflict, setConflict] = useState<{
    name: string; missing: boolean; finish: (choice: "cancel" | "copy" | "overwrite") => void;
  } | null>(null);
  const saving = useRef(false);
  const installing = useRef(false);
  const [indentation, setIndentation] = useState(() => localStorage.getItem("indent") ?? "auto");
  const t = strings[lang];

  const handles = useRef(new Map<number, DocumentHandle>());
  const tabsRef = useRef(tabs);
  tabsRef.current = tabs;
  const activeRef = useRef(activeId);
  activeRef.current = activeId;
  const untitledCount = useRef(0);
  const writeCheckpoint = useMemo(() => checkpointWriter(saveSession), []);
  const checkpointStart = useRef<number | null>(null);
  const sessionBlocked = useRef(false);
  const [checkpointFailed, setCheckpointFailed] = useState(false);
  const [recovery, setRecovery] = useState<{ recovered: boolean; skipped: number } | null>(null);
  const sessionTimer = useRef<number | undefined>(undefined);
  /** False until the previous session has been restored, so it is not overwritten early. */
  const sessionReady = useRef(false);

  const active = tabs.find((tab) => tab.id === activeId) ?? null;
  const title = useCallback((tab: Tab) => tab.label ?? (tab.path ? baseName(tab.path) : t.untitled(tab.untitled)), [t]);

  useEffect(() => {
    saveLang(lang);
    void setMenuLanguage(lang === "pl").catch(console.error);
  }, [lang]);
  const themeRef = useRef(theme);
  themeRef.current = theme;
  useEffect(() => applyTheme(theme), [theme]);
  useEffect(() => watchSystemTheme(() => themeRef.current), []);

  const notify = useCallback((text: string, tone: ToastMessage["tone"] = "info") => {
    const id = Date.now();
    setToast({ id, text, tone });
    window.setTimeout(() => setToast((cur) => (cur?.id === id ? null : cur)), 3200);
  }, []);

  // ---- session -----------------------------------------------------------

  const persistNow = useCallback(async () => {
    window.clearTimeout(sessionTimer.current);
    checkpointStart.current = null;
    if (!sessionReady.current || sessionBlocked.current) return false;
    const docs = tabsRef.current.filter(tab => !tab.label);
    if (docs.some(tab => tab.dirty && tab.info.editable && handles.current.get(tab.id)?.getText() == null)) {
      setCheckpointFailed(true);
      return false;
    }
    const list = docs.filter(tab => tab.path !== null || handles.current.get(tab.id)?.getText());
    const session: Session = {
      version: 1,
      active: Math.max(0, list.findIndex((tab) => tab.id === activeRef.current)),
      tabs: list
        // Read-only documents and empty scratch tabs have nothing to restore beyond the path.
        .map((tab): SessionTab => {
          const unsaved = tab.dirty || tab.path === null;
          const text = unsaved ? (handles.current.get(tab.id)?.getText() ?? null) : null;
          return { scratch: tab.path === null ? tab.scratch : undefined, view: { ...tab.view, treeOnly: tab.treeOnly }, path: tab.path, dialect: tab.info.dialect, text, draftId: unsaved && tab.path ? tab.id : undefined, large: unsaved && !tab.info.editable && tab.info.treeEditable ? tab.id : undefined };
        }),
    };
    const saved = await writeCheckpoint(JSON.stringify(session));
    setCheckpointFailed(!saved);
    return saved;
  }, [writeCheckpoint]);

  const install = async (version: string) => {
    if (installing.current || busy || !sessionReady.current || saving.current ||
        [...handles.current.values()].some((h) => h.pending())) throw "sessionBusy";
    if (tabsRef.current.some((tab) => !tab.label && tab.dirty &&
        (tab.path !== null || handles.current.get(tab.id)?.getText()))) throw "unsavedTabs";
    installing.current = true;
    try {
      if (!(await persistNow())) throw "sessionFailed";
      await installUpdate(version);
    } catch (error) {
      installing.current = false;
      throw error;
    }
  };

  const persistSoon = useCallback(() => {
    window.clearTimeout(sessionTimer.current);
    const now = performance.now();
    checkpointStart.current ??= now;
    sessionTimer.current = window.setTimeout(() => void persistNow(), checkpointDelay(now - checkpointStart.current));
  }, [persistNow]);

  // Retire discarded drafts as soon as the updated tab list has rendered.
  const previousCount = useRef(0);
  useEffect(() => {
    if (tabs.length < previousCount.current) void persistNow();
    else persistSoon();
    previousCount.current = tabs.length;
  }, [tabs, activeId, persistNow, persistSoon]);

  // ---- tabs --------------------------------------------------------------

  const addTab = useCallback((opened: Opened, dirty: boolean, background?: { label: string; key?: string; gitPath?: string }, view: ViewState = {}, scratch?: string) => {
    const untitled = opened.info.path === null && !background ? ++untitledCount.current : 0;
    const tab: Tab = { view, scratch: untitled ? scratch ?? crypto.getRandomValues(new Uint32Array(4)).join("-") : undefined, id: opened.info.id, path: opened.info.path, untitled, label: background?.label, snapshotKey: background?.key, gitPath: background?.gitPath, treeOnly: view.treeOnly ?? (!opened.info.editable && opened.info.bytes > 20 * 1024 * 1024), dirty, info: opened.info, initialText: opened.text,
      saved: dirty ? null : opened.text ?? opened.info.stateId };
    setTabs((prev) => [...prev, tab]);
    if (!background) setActiveId(tab.id);
    return tab;
  }, []);

  const openPath = useCallback(
    async (path: string) => {
      const ext = path.split(".").pop()?.toLowerCase();
      const format = ext === "yml" ? "yaml" : ext;
      if (format === "csv") {
        setImportPath(path);
        setExchange(format);
        remember(path);
        return;
      }
      const existing = tabsRef.current.find((tab) => tab.path === path);
      if (existing) {
        setActiveId(existing.id);
        return;
      }
      setBusy(true);
      loading.current = path;
      setProgress(0);
      setPreviewPath(null);
      const preview = window.setTimeout(() => {
        if (loading.current === path) setPreviewPath(path);
      }, 160);
      try {
        addTab(await openDocument(path), false);
        remember(path);
      } catch (e) {
        if (e === "fileChanged") { notify(t.fileChangedDuringLoad, "danger"); return; }
        if (e === "paged") { setPaged(path); remember(path); return; }
        notify(`${t.openFailed}: ${String(e)}`, "danger");
      } finally {
        window.clearTimeout(preview);
        if (loading.current === path) {
          loading.current = null;
          setPreviewPath(null);
          setBusy(false);
        }
      }
    },
    [addTab, notify, remember, t],
  );

  const newTab = useCallback(
    async (text = "", dialect: Dialect = "json") => {
      try {
        addTab(await newDocument(text, dialect), text !== "");
      } catch (e) {
        notify(String(e), "danger");
      }
    },
    [addTab, notify],
  );

  const pick = useCallback(async () => {
    const path = await openDialog({ multiple: false, filters: [{ name: "JSON, YAML, TOML, XML, CSV", extensions: [...JSON_FILTER[0].extensions, "yaml","yml","toml","xml","csv"] }] });
    if (typeof path === "string") void openPath(path);
  }, [openPath,t]);

  const removeTab = useCallback((id: number) => {
    handles.current.delete(id);
    void closeDocument(id).catch(() => {});
    const list = tabsRef.current;
    const at = list.findIndex((tab) => tab.id === id);
    if (activeRef.current === id) {
      const neighbour = list[at + 1] ?? list[at - 1] ?? null;
      setActiveId(neighbour ? neighbour.id : null);
    }
    setTabs((prev) => prev.filter((tab) => tab.id !== id));
  }, []);

  const closeTab = useCallback(
    (id: number) => {
      const tab = tabsRef.current.find((x) => x.id === id);
      if (!tab) return;
      if (saving.current || handles.current.get(id)?.pending()) { notify(t.pending); return; }
      const text = handles.current.get(id)?.getText() ?? "";
      // An untouched or empty scratch tab holds nothing worth asking about.
      if (tab.dirty && (tab.path !== null || text !== "")) setClosing(id);
      else removeTab(id);
    },
    [removeTab, notify, t],
  );

  /** Saves a tab; asks for a location for Save As or a scratch document. Resolves to false if cancelled or failed. */
  const save = useCallback(
    async (id: number, saveAs = false): Promise<boolean> => {
      const tab = tabsRef.current.find((x) => x.id === id);
      const handle = handles.current.get(id);
      if (!tab || !handle || !tab.info.treeEditable) return false;
      if (saving.current) return false;
      saving.current = true;
      try {
        const choose = () => saveDialog({ filters: isSource(tab.info.dialect) ? [{name:dialectNames[tab.info.dialect], extensions:tab.info.dialect === "yaml" ? ["yaml","yml"] : [tab.info.dialect]}] : JSON_FILTER, defaultPath: tab.path ?? title(tab) + "." + tab.info.dialect });
        let path: string | null = null;
        if (saveAs || tab.path === null) {
          path = await choose();
          if (!path) return false;
        }
        const text = await handle.flush();
        if (text === null && tab.info.editable) return false;
        let result = await saveDocument(id, text, path);
        while (result.status === "conflict") {
          const { observed } = result;
          const choice = await new Promise<"cancel" | "copy" | "overwrite">((finish) => {
            setConflict({ name: title(tab), missing: observed === "missing", finish });
          });
          setConflict(null);
          if (choice === "cancel") return false;
          if (choice === "copy") {
            path = await choose();
            if (!path) return false;
          }
          if (handle.getText() !== text || handle.pending()) throw new Error(t.pending);
          result = await saveDocument(id, text, path, choice === "overwrite" ? observed : undefined);
        }
        const written = result.path;
        // Typing during the save keeps the document dirty.
        const still = handle.getText() !== text || (text === null &&
          (handle.pending() || tabsRef.current.find((x) => x.id === id)?.info.revision !== tab.info.revision));
        remember(written);
        setTabs((prev) => prev.map((x) => (x.id === id ? { ...x, path: written, dirty: still, saved: text ?? tab.info.stateId } : x)));
        notify(result.history ? t.saved : t.historyFailed, result.history ? "ok" : "danger");
        return !still;
      } catch (e) {
        notify(`${t.saveFailed}: ${String(e)}`, "danger");
        return false;
      } finally {
        saving.current = false;
      }
    },
    [notify, t, title],
  );

  const onInfo = useCallback((info: DocInfo, text: string | null) => {
    setTabs((prev) => prev.map((tab) => tab.id === info.id
      ? { ...tab, info: { ...info, path: tab.path }, dirty: tab.saved !== (text ?? info.stateId) }
      : tab));
  }, []);

  const onEdited = useCallback(
    (id: number) => {
      setTabs((prev) => (prev.some((tab) => tab.id === id && !tab.dirty) ? prev.map((tab) => (tab.id === id ? { ...tab, dirty: true } : tab)) : prev));
      persistSoon();
    },
    [persistSoon],
  );

  // ---- start-up: restore the last session, then the file from the command line

  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    (async () => {
      setBusy(true);
      let session: Session | null = null;
      let skipped = 0;
      let recovered = false;
      try {
        ({ session, skipped, recovered } = await loadSession<Session>());
      } catch {
        // Do not publish a blank session over a file that could not be read.
        sessionBlocked.current = true;
        setCheckpointFailed(true);
      }
      const restored: number[] = [];
      for (const [index, saved] of (session?.tabs ?? []).entries()) {
        try {
          if (saved.path === null) {
            restored[index] = addTab(await newDocument(saved.text ?? "", saved.dialect), true, undefined, saved.view, saved.scratch).id;
            continue;
          }
          const opened = await openDocument(saved.path, saved.draft, saved.text, saved.baseline, saved.dialect).catch(() => null);
          if (opened) restored[index] = addTab(opened, !!saved.draft || saved.text !== null, undefined, saved.view).id;
          else if (saved.text !== null) restored[index] = addTab(await newDocument(saved.text, saved.dialect), true, undefined, saved.view).id;
          else {
            skipped++;
            if (saved.draft) sessionBlocked.current = true;
            notify(t.restoreFailed(baseName(saved.path)), "danger");
          }
        } catch {
          skipped++;
          sessionBlocked.current = true;
        }
      }
      if (sessionBlocked.current) setCheckpointFailed(true);
      if (recovered || skipped) setRecovery({ recovered, skipped });
      if (session && restored[session.active] !== undefined) setActiveId(restored[session.active]);
      const path = await initialPath().catch(() => null);
      setBusy(false);
      sessionReady.current = true;
      if (path) await openPath(path);
    })();
  }, [addTab, notify, openPath, t]);

  useEffect(() => {
    const drain = async () => {
      if (!sessionReady.current || installing.current) return;
      for (const path of await takeFiles()) await openPath(path);
    };
    const stop = listen("files-opened", drain);
    void stop.then(drain);
    return () => { void stop.then((off) => off()); };
  }, [openPath, busy]);

  // Write the session before the window goes away, so unsaved tabs come back.
  useEffect(() => {
    const unlisten = getCurrentWindow().onCloseRequested(async (event) => {
      if (installing.current || !sessionReady.current || saving.current || [...handles.current.values()].some((h) => h.pending())) {
        event.preventDefault();
        notify(t.pending);
      } else {
        const before = tabsRef.current;
        const saved = await persistNow();
        if (before !== tabsRef.current || checkpointStart.current !== null || saving.current ||
            (!saved && before.some(tab => !tab.label && tab.dirty))) {
          event.preventDefault();
          notify(saved ? t.pending : t.draftFailed, "danger");
        }
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [persistNow, notify, t]);

  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && !installing.current) {
        const paths = event.payload.paths;
        void (async () => { for (const path of paths) await openPath(path); })();
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [openPath]);

  // ---- commands ----------------------------------------------------------

  const editable = active?.info.editable === true && active.initialText !== null;
  const source = isSource(active?.info.dialect);
  const writable = !!active?.info.treeEditable;
  const toggleTree = useCallback(() => {
    if (active?.treeOnly) {
      setTabs((prev) => prev.map((tab) => tab.id === active.id ? { ...tab, treeOnly: false } : tab));
      setShowTree(true);
    } else setShowTree((s) => !s);
  }, [active]);
  const toggleText = useCallback(() => {
    if (!active) return;
    setShowTree(true);
    setTabs((prev) => prev.map((x) => x.id === active.id ? { ...x, treeOnly: !x.treeOnly } : x));
  }, [active]);
  const openTool = useCallback(async (tool: "table" | "schema") => {
    const id = activeRef.current;
    if (id === null) return;
    try {
      await handles.current.get(id)?.flush();
      if (activeRef.current === id) handles.current.get(id)?.showPanel(tool);
    } catch (e) { notify(String(e), "danger"); }
  }, [notify]);
  const hasProblems = (active?.info.diagnosticCount ?? 0) > 0 && (active?.info.bytes ?? 0) > 0;
  const themeLabel = { system: t.themeSystem, light: t.themeLight, dark: t.themeDark }[theme];
  const ThemeIcon = { system: Monitor, light: Sun, dark: Moon }[theme];

  /** Opens the search panel once the index matches the text being edited. */
  const openSearch = useCallback(async () => {
    const id = activeRef.current;
    if (id === null) return;
    try {
      await handles.current.get(id)?.flush();
      if (activeRef.current === id) {
        setSearchArea(handles.current.get(id)?.searchArea() ?? null);
        setSearching(true);
      }
    } catch (e) { notify(String(e), "danger"); }
  }, [notify]);

  const formatTime = useCallback((at: number) => new Date(at).toLocaleString(lang, { dateStyle: "medium", timeStyle: "medium" }), [lang]);

  /** Opens the comparison panel with the earlier saves of the active file. */
  const openCompare = useCallback(async () => {
    const tab = tabsRef.current.find((x) => x.id === activeRef.current);
    if (!tab) return;
    setVersions(tab.path ? await listVersions(tab.path).catch(() => []) : []);
    setComparing(true);
  }, []);

  const flushDoc = useCallback((doc: number) => handles.current.get(doc)?.flush() ?? Promise.resolve(null), []);

  const commands = useMemo((): Command[] => {
    const id = active?.id;
    const run = (kind: TransformKind) => () => void handles.current.get(id ?? -1)?.run(kind);
    const copy = (format: keyof PathFormats) => () => void handles.current.get(id ?? -1)?.copyPath(format);
    return [
      { id: "new", label: t.newTab, shortcut: "⌘N", run: () => void newTab() },
      ...(["yaml","toml","xml"] as const).map(mode => ({id:"new-"+mode, label:t.newTab+" · "+dialectNames[mode],run:()=>void newTab("",mode)})),
      { id: "open", label: t.open, shortcut: "⌘O", run: () => void pick() },
      { id: "save", label: t.save, shortcut: "⌘S", disabled: !writable, run: () => id !== undefined && void save(id) },
      { id: "saveAs", label: t.saveAs, shortcut: "⇧⌘S", disabled: !writable, run: () => id !== undefined && void save(id, true) },
      { id: "close", label: t.closeTab, shortcut: "⌘W", disabled: id === undefined, run: () => id !== undefined && closeTab(id) },
      { id: "format", label: t.format, shortcut: "⇧⌘F", disabled: !writable, run: run("format") },
      { id: "minify", label: t.minify, disabled: !writable, run: run("minify") },
      { id: "repair", label: t.repair, disabled: !writable || !hasProblems || active?.info.dialect !== "json" || !active.info.diagnostics.some((d) => d.repairable), run: run("repair") },
      { id: "copyJsonPath", label: t.copyPathAs("JSONPath"), disabled: id === undefined, run: copy("jsonPath") },
      { id: "copyJq", label: t.copyPathAs("jq"), disabled: id === undefined, run: copy("jq") },
      { id: "copyPointer", label: t.copyPathAs("JSON Pointer"), disabled: id === undefined, run: copy("pointer") },
      { id: "copyJs", label: t.copyPathAs("JavaScript"), disabled: id === undefined, run: copy("js") },
      ...recent.map((path, i) => ({ id: "recent-" + i, label: t.recentFiles + " · " + path, run: () => void openPath(path) })),
      { id: "clearRecent", label: t.clearRecent, disabled: !recent.length, run: () => setRecent([]) },
      ...(["navBack", "navForward", "pinPath", "nextIssue"] as const).map((cmd, i) => ({
        id: cmd, label: t[cmd], shortcut: ["⌘[", "⌘]", "⇧⌘B", "F8"][i],
        disabled: !active, run: () => handles.current.get(id ?? -1)?.navigate(cmd),
      })),
      { id: "text", label: t.textPanel, shortcut: "⇧⌘1", disabled: !active, run: toggleText },
      { id: "tree", shortcut: "⇧⌘2", label: active?.treeOnly ? t.showText : t.toggleTree, run: toggleTree },
      ...(["replace", "organize"] as const).map((cmd) => ({ id: cmd, label: t[cmd], shortcut: cmd === "replace" ? "⇧⌘H" : "⇧⌘O",
        disabled: !writable || hasProblems, run: () => void handles.current.get(id ?? -1)?.bulk(cmd) })),
      { id: "inspect", label: t.inspect, shortcut: "⇧⌘I", disabled: !active, run: () => void handles.current.get(id ?? -1)?.inspect() },
      { id: "table", label: t.table, disabled: !active, run: () => void openTool("table") },
      { id: "schema", label: "JSON Schema", disabled: !active, run: () => void openTool("schema") },
      { id: "theme", label: `${t.switchTheme} (${themeLabel})`, run: () => setTheme((cur) => THEMES[(THEMES.indexOf(cur) + 1) % THEMES.length]) },
      { id: "language", label: t.switchLanguage, run: () => setLang((cur) => (cur === "pl" ? "en" : "pl")) },
      ...[...conversions, ...imports].map(mode => ({ id: mode, label: t[mode],
        disabled: conversions.includes(mode) && (id === undefined || hasProblems),
        run: async () => {
          try {
            if (id !== undefined) await handles.current.get(id)?.flush();
            setExchange(mode);
          } catch (e) { notify(String(e), "danger"); }
        } })),
      { id: "goto", label: t.goTo, shortcut: "⌘P", disabled: id === undefined, run: () => void openSearch() },
      { id: "compare", label: t.compare, shortcut: "⌘D", disabled: id === undefined, run: () => void openCompare() },
      { id: "about", label: t.about, run: () => setAbout("info") },
      { id: "updates", label: t.checkUpdates, run: () => setAbout("updates") },
      { id: "palette", label: t.commandPalette, shortcut: "⌘K", run: () => setPalette(true) },
    ].filter(c => !source || !["format","minify","organize","replace","goto","copyJsonPath","copyJq","copyPointer","copyJs","inspect","table","schema","pinPath",...conversions].includes(c.id));
  }, [source, active, recent, openPath, toggleText, writable, toggleTree, openTool, closeTab, editable, hasProblems, newTab, openCompare, openSearch, pick, save, t, themeLabel]);

  const commandsRef = useRef(commands);
  commandsRef.current = commands;
  /** A shortcut can arrive both as a key press and as a native menu event; run it once. */
  const lastRun = useRef({ id: "", at: 0, source: "" });
  const execute = useCallback((id: string, source: "ui" | "key" | "menu" = "ui") => {
    if (document.querySelector('dialog[open], [role="alertdialog"], [role="dialog"]') && source !== "ui") return;
    const now = Date.now();
    const last = lastRun.current;
    if (last.id === id && last.source !== source && source !== "ui" && last.source !== "ui" && now - last.at < 250) return;
    lastRun.current = { id, at: now, source };
    const command = commandsRef.current.find((c) => c.id === id);
    if (command && !command.disabled) command.run();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.altKey) return;
      const key = e.key.toLowerCase();
      const id =
        key === "[" ? "navBack" : key === "]" ? "navForward"
        : e.shiftKey && e.code === "Digit1" ? "text"
        : e.shiftKey && e.code === "Digit2" ? "tree"
        : e.shiftKey && key === "b" ? "pinPath"
        : key === "h" && e.shiftKey ? "replace"
        : key === "o" ? (e.shiftKey ? "organize" : "open")
        : key === "n" ? "new"
        : key === "s" ? (e.shiftKey ? "saveAs" : "save")
        : key === "w" ? "close"
        : key === "k" ? "palette"
        : key === "p" ? "goto"
        : key === "d" ? "compare"
        : key === "i" && e.shiftKey ? "inspect"
        : key === "f" && e.shiftKey ? "format"
        : null;
      if (!id) return;
      e.preventDefault();
      e.stopPropagation();
      execute(id, "key");
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [execute]);

  useEffect(() => {
    const unlisten = listen<string>("menu", (event) => execute(event.payload, "menu"));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [execute]);

  const opening = progress === 100 ? t.indexing : t.opening + (progress ? " " + progress + "%" : "");
  const firstProblem = active?.info.diagnostics[0];
  const canRepair = writable && hasProblems && active?.info.dialect === "json" && active.info.diagnostics.some((d) => d.repairable);
  useEffect(() => setIssues(false), [activeId]);
  const closingTab = tabs.find((tab) => tab.id === closing) ?? null;

  return (
    <div className="relative flex h-full flex-col">
      <header className="toolbar flex h-11 shrink-0 items-center gap-1 overflow-x-auto border-b border-border bg-panel px-2">
        <Button variant="primary" icon={<FolderOpen size={ICON} />} shortcut="⌘O" onClick={() => execute("open")}>
          {t.open}
        </Button>
        <Button icon={<FilePlus size={ICON} />} shortcut="⌘N" onClick={() => execute("new")}>
          {t.newTab}
        </Button>
        <Button icon={<Save size={ICON} />} shortcut="⌘S" disabled={!writable || !active?.dirty} onClick={() => execute("save")}>
          {t.save}
        </Button>
        <Divider />
        <Button icon={<AlignLeft size={ICON} />} title={t.formatTip} shortcut="⇧⌘F" disabled={source || !writable} onClick={() => execute("format")}>
          {t.format}
        </Button>
        <Button icon={<Minimize2 size={ICON} />} title={t.minifyTip} disabled={source || !writable} onClick={() => execute("minify")}>
          {t.minify}
        </Button>
        <Button icon={<Wrench size={ICON} />} title={active && active.info.dialect !== "json" ? t.strictRepair : t.repair} disabled={!canRepair} onClick={() => execute("repair")}>
          {t.repair}
        </Button>
        <span className="flex-1" />
        <Button icon={<Table2 size={ICON} />} title={t.table} aria-label={t.table} disabled={source || !active} onClick={() => execute("table")} />
        <Button icon={<FileCheck2 size={ICON} />} title={t.schemaTip} aria-label="JSON Schema" disabled={source || !active} onClick={() => execute("schema")} />
        <Button icon={<Search size={ICON} />} title={t.searchTip} aria-label={t.goTo} shortcut="⌘P" disabled={source || !active} onClick={() => execute("goto")} />
        <Button icon={<GitCompareArrows size={ICON} />} title={t.compare} aria-label={t.compare} shortcut="⌘D" disabled={!active} onClick={() => execute("compare")} />
        <Button icon={<CommandIcon size={ICON} />} title={t.commandPalette} aria-label={t.commandPalette} shortcut="⌘K" onClick={() => setPalette(true)} />
        {active && <Button icon={<PanelLeft size={ICON}/>} title={active.treeOnly ? t.showText : t.hideText}
          shortcut="⇧⌘1" aria-pressed={!active.treeOnly} onClick={toggleText} />}
        <Button icon={<PanelRight size={ICON} />} title={t.toggleTree+" · "+t.treeKeys} aria-label={t.toggleTree} aria-pressed={showTree || !!active?.treeOnly} disabled={active?.treeOnly} onClick={toggleTree} />
        <Button icon={<Info size={ICON} />} title={t.about} aria-label={t.about} onClick={() => execute("about")} />
        <Button icon={<ThemeIcon size={ICON} />} title={t.switchTheme + " · " + themeLabel} aria-label={t.switchTheme} onClick={() => execute("theme")} />
        <Button icon={<Languages size={ICON} />} title={t.languageTip} onClick={() => execute("language")}>
          {lang.toUpperCase()}
        </Button>
      </header>

      {checkpointFailed && (
        <div role="alert" className="flex shrink-0 items-center gap-2 border-b border-border bg-panel px-3 py-1 text-[13px] text-danger">
          <span className="flex-1">{sessionBlocked.current ? t.sessionBlocked : t.draftFailed}</span>
          {!sessionBlocked.current && <Button onClick={() => void persistNow()}>{t.tryAgain}</Button>}
        </div>
      )}
      {recovery && (
        <div role="status" className="flex shrink-0 items-center gap-2 border-b border-border bg-panel px-3 py-1 text-[13px] text-warn">
          <span className="flex-1">{recovery.recovered && t.recovery} {recovery.skipped > 0 && t.skippedTabs(recovery.skipped)}</span>
          <Button title={t.close} aria-label={t.close} onClick={() => setRecovery(null)}><X size={14}/></Button>
        </div>
      )}

      {tabs.length > 0 && (
        <div className="flex h-8 shrink-0 items-stretch overflow-x-auto border-b border-border bg-panel" role="tablist">
          {tabs.map((tab) => {
            const isActive = tab.id === activeId;
            return (
              <div
                key={tab.id}
                role="tab"
                aria-selected={isActive}
                data-tip={tab.path ?? title(tab)}
                className={`group flex max-w-56 min-w-24 items-center gap-1.5 border-r border-border pr-1 pl-3 text-[12px] ${isActive ? "bg-bg text-text" : "text-muted hover:text-text"}`}
                onMouseDown={(e) => {
                  if (e.button === 1) {
                    e.preventDefault();
                    closeTab(tab.id);
                  } else if (e.button === 0) setActiveId(tab.id);
                }}
              >
                <span className="truncate">{title(tab)}</span>
                <span className="flex-1" />
                {tab.dirty && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent group-hover:hidden" data-tip={t.unsaved} />}
                <button
                  type="button"
                  aria-label={t.closeTab} data-shortcut="⌘W"
                  className={`rounded p-0.5 hover:bg-raised ${tab.dirty ? "hidden group-hover:block" : "opacity-0 group-hover:opacity-100"} ${isActive && !tab.dirty ? "opacity-60" : ""}`}
                  onMouseDown={(e) => e.stopPropagation()}
                  onClick={() => closeTab(tab.id)}
                >
                  <X size={12} />
                </button>
              </div>
            );
          })}
          <button type="button" aria-label={t.newTab} data-shortcut="⌘N" className="px-2 text-muted hover:text-text" onClick={() => execute("new")}>
            <Plus size={14} />
          </button>
        </div>
      )}

      <main className="min-h-0 flex-1">
        {tabs.map((tab) => (
          <DocumentView
            key={tab.id}
            ref={(handle) => {
              if (handle) handles.current.set(tab.id, handle);
            }}
            gitBase={tab.path ? tabs.filter((x) => x.gitPath === tab.path).pop()?.id : undefined}
            openJson={(text) => void newTab(text)}
            session={tab.view}
            persistView={persistSoon}
            initialInfo={tab.info}
            initialText={tab.initialText}
            active={tab.id === activeId}
            showTree={showTree || tab.treeOnly}
            showText={!tab.treeOnly}
            onShowTree={() => setShowTree(true)}
            t={t}
            notify={notify}
            onInfo={onInfo}
            onEdited={() => onEdited(tab.id)}
            indentation={indentation}
          />
        ))}
        {tabs.length === 0 && (
          <div className="flex h-full flex-col items-center justify-center gap-2 text-muted">
            <FolderOpen size={32} strokeWidth={1.25} />
            <div className="text-lg text-text">{busy ? opening : t.emptyTitle}</div>
            {!busy && <div>{t.emptyHint}</div>}
            {!busy && recent.length > 0 && <section className="mt-4 w-96 max-w-[90%] text-xs">
              <div className="mb-1 flex justify-between">{t.recentFiles}<button className="hover:text-accent" onClick={() => setRecent([])}>{t.clearRecent}</button></div>
              {recent.slice(0,5).map((path) => <button key={path} data-tip={path} className="block w-full truncate rounded px-2 py-1.5 text-left text-text hover:bg-panel" onClick={() => void openPath(path)}>{baseName(path)} <span className="text-muted">{path}</span></button>)}
            </section>}
          </div>
        )}
      </main>

      {active && (
        <footer className="flex h-7 shrink-0 items-center gap-3 overflow-x-auto border-t border-border bg-panel px-3 text-[12px] whitespace-nowrap text-muted">
          {active.info.bytes === 0 ? (
            <span />
          ) : source && !active.info.editable ? <span>{t.readOnly}</span> : !firstProblem ? (
            <span className="text-ok">● {t.valid.replace("JSON", dialectNames[active.info.dialect])}</span>
          ) : (
            <button
              type="button"
              data-tip={t.issues}
              className="flex min-w-0 items-center gap-2 text-left"
              onClick={() => setIssues((v) => !v)}
            >
              {hasProblems && <span className="shrink-0 text-danger">● {t.problems(active.info.diagnosticCount)}</span>}
              {active.info.warningCount > 0 && <span className="shrink-0 text-warn">● {t.warnings(active.info.warningCount)}</span>}
              <span className="truncate">{t.problem[firstProblem.problem] ?? firstProblem.problem} ({firstProblem.line + 1}:{firstProblem.column + 1})</span>
            </button>
          )}
          {!active.info.editable && !source && <span>{writable ? t.treeOnly : t.readOnly}</span>}
          <span className="flex-1" />
          {busy && <span>{opening}</span>}
          <select data-tip={t.syntax} aria-label={t.syntax} disabled={!editable && source} value={active.info.dialect}
            className="shrink-0 rounded bg-transparent font-medium text-text hover:bg-raised"
            onChange={(e) => void handles.current.get(active.id)?.changeDialect(e.target.value as Dialect)}>
            {Object.entries(dialectNames).map(([id, name]) => <option key={id} disabled={!editable && isSource(id as Dialect)} value={id}>{name}</option>)}
          </select>
          <span className="shrink-0">UTF-8</span>
          <select aria-label={t.fontFamily} data-tip={t.fontFamily} value={font} className="max-w-28 shrink-0 rounded bg-transparent hover:text-text"
            onChange={(e) => setFont(e.target.value)}>
            {["Menlo", "Monaco", "SF Mono", "Courier New", "Andale Mono"].map((f) => <option key={f}>{f}</option>)}
          </select>
          <select aria-label={t.fontScale} data-tip={t.fontScale} value={size} className="shrink-0 rounded bg-transparent hover:text-text"
            onChange={(e) => setSize(Number(e.target.value))}>
            {[11,12,13,14,15,16,18,20,22].map((n) => <option key={n}>{n}</option>)}
          </select>
          {editable && <select data-tip={t.indentation} aria-label={t.indentation} value={indentation}
            className="shrink-0 rounded bg-transparent text-muted hover:text-text"
            onChange={(e) => { setIndentation(e.target.value); localStorage.setItem("indent", e.target.value); }}>
            <option value="auto">{t.indentation} · {t.automatic}</option>
            <option value="2">2 {t.spaces}</option>
            <option value="4">4 {t.spaces}</option>
            <option value="tab">{t.tabIndent}</option>
          </select>}
          <span>{formatBytes(active.info.bytes, lang)}</span>
          <span>
            {active.info.lineCount.toLocaleString(lang)} {t.lines}
          </span>
          <span>
            {active.info.nodeCount.toLocaleString(lang)} {t.nodes}
          </span>
        </footer>
      )}

      {searching && active && (
        <SearchPanel
          area={searchArea}
          doc={active.id}
          t={t}
          onClose={() => setSearching(false)}
          onPick={(hit) => handles.current.get(active.id)?.reveal(hit.line, hit.column, hit.kind === "line" ? undefined : hit.id)}
          onExtract={(query) => {
            extract(active.id, query).then(
              (text) => void newTab(text, active.info.dialect === "jsonl" ? "json" : active.info.dialect),
              (e) => notify(e === "tooLarge" ? t.tooLarge : e === "invalidDocument" ? t.invalidDocument : String(e), "danger"),
            );
          }}
        />
      )}
      {comparing && active && (
        <ComparePanel
          doc={{ id: active.id, title: title(active), source, writable: active.info.treeEditable, editable: active.info.editable }}
          merge={async (id, rev, op) => {
            const handle = handles.current.get(id);
            if (!handle) throw "treeBusy";
            await handle.merge(rev, op);
          }}
          others={tabs.filter((tab) => tab.id !== active.id).map((tab) => ({ id: tab.id, title: title(tab), source:isSource(tab.info.dialect), writable:tab.info.treeEditable, editable:tab.info.editable }))}
          versions={versions}
          formatTime={formatTime}
          file={active.path}
          onOpenVersion={async (version) => {
            if (!active.path) throw new Error(t.openFailed);
            const key = typeof version === "string" ? undefined : JSON.stringify([active.path, version.at]);
            const existing = key && tabs.find((tab) => tab.snapshotKey === key);
            if (existing) return existing.id;
            const label = `${baseName(active.path)} · ${version === "git" ? t.git : version === "disk" ? t.diskVersion : formatTime(version.at)}`;
            const snapshot = version === "git" ? await openGit(active.id) : version === "disk" ? await openDisk(active.id) : await openVersion(active.path, version.at);
            return addTab(snapshot, false, { label, key, gitPath: version === "git" ? active.path : undefined }).id;
          }}
          onRestore={(id) => {
            const source = tabs.find((tab) => tab.id === id);
            if (!source || !writable) return;
            if (active.dirty && (!editable || source.info.bytes > 20 * 1024 * 1024)) {
              notify(t.saveBeforeRestore, "danger");
              return;
            }
            setComparing(false);
            setRestore({ target: active, source });
          }}
          t={t}
          flush={flushDoc}
          onClose={() => setComparing(false)}
          onPick={(doc, hit) => {
            setActiveId(doc);
            // The view has to be visible before it can scroll to the position.
            window.setTimeout(() => handles.current.get(doc)?.reveal(hit.line, hit.column, hit.kind === "line" ? undefined : hit.id), 50);
          }}
        />
      )}
      {previewPath && !paged && progress > 0 && <PageReader key={previewPath} path={previewPath} status={opening} t={t} close={() => setPreviewPath(null)} />}
      {paged && <PageReader path={paged} t={t} close={() => setPaged(null)} />}
      {exchange && <Suspense fallback={null}><Exchange key={importPath} file={importPath} mode={exchange} t={t} doc={active?.id} close={() => { setExchange(null); setImportPath(undefined); }} openResult={text => void newTab(text)}/></Suspense>}
      {about && <About install={install} t={t} lang={lang} checkNow={about === "updates"} close={() => setAbout(null)} />}
      {palette && <CommandPalette commands={commands} onClose={() => setPalette(false)} t={t} />}
      {restore && (
        <ConfirmDialog title={t.restoreTitle} body={`${title(restore.source)}. ${t.restoreBody}`}
          confirm={t.restore} cancel={t.cancel} onCancel={() => setRestore(null)}
          onConfirm={() => {
            const { target, source } = restore;
            setRestore(null);
            const current = tabsRef.current.find((x) => x.id === target.id);
            if (!current || current.path !== target.path || current.info.revision !== target.info.revision) {
              notify(t.treeBusy, "danger");
              return;
            }
            void handles.current.get(target.id)?.restore(source.info).then(
              () => notify(t.restored, "ok"), (e) => notify(String(e), "danger"),
            );
          }} />
      )}
      {conflict && (
        <ConfirmDialog title={conflict.missing ? t.missing : t.conflict}
          body={conflict.name + " — " + (conflict.missing ? t.missingBody : t.conflictBody)}
          confirm={t.saveAs} discard={conflict.missing ? t.recreate : t.overwrite} cancel={t.cancel}
          onCancel={() => conflict.finish("cancel")} onConfirm={() => conflict.finish("copy")}
          onDiscard={() => conflict.finish("overwrite")} />
      )}
      {issues && active && firstProblem && (
        <div className="fixed inset-0 z-30" onMouseDown={() => setIssues(false)}
          onKeyDown={(e) => { if (e.key === "Escape") setIssues(false); }}>
          <section className="absolute bottom-8 left-2 max-h-[50vh] w-[510px] max-w-[94vw] overflow-auto rounded-lg border border-border bg-raised shadow-xl"
            onMouseDown={(e) => e.stopPropagation()}>
            <div className="sticky top-0 flex items-center justify-between border-b border-border bg-panel px-3 py-1">
              <strong>{t.issues}</strong>
              <Button autoFocus title={t.close} onClick={() => setIssues(false)}><X size={14}/></Button>
            </div>
            {active.info.diagnostics.map((d, i) => (
              <button key={i} className="flex w-full gap-3 px-3 py-2 text-left hover:bg-accent-soft"
                onClick={() => {
                  setIssues(false);
                  handles.current.get(active.id)?.reveal(d.line, d.column, d.node ?? undefined);
                }}>
                <span className={d.node !== null ? "text-warn" : "text-danger"}>●</span>
                <span className="min-w-16 font-mono text-muted">{d.line+1}:{d.column+1}</span>
                {t.problem[d.problem] ?? d.problem}
              </button>
            ))}
            {active.info.diagnostics.length < active.info.diagnosticCount + active.info.warningCount &&
              <p className="px-3 py-2 text-muted">{t.partial}</p>}
          </section>
        </div>
      )}
      {closingTab && (
        <ConfirmDialog
          title={t.closeTitle(title(closingTab))}
          body={t.closeBody}
          confirm={t.save}
          discard={t.dontSave}
          cancel={t.cancel}
          onCancel={() => setClosing(null)}
          onDiscard={() => {
            setClosing(null);
            removeTab(closingTab.id);
          }}
          onConfirm={() => {
            const id = closingTab.id;
            setClosing(null);
            void save(id).then((ok) => ok && removeTab(id));
          }}
        />
      )}
      <Tooltips />
      <Toast message={toast} />
    </div>
  );
}
