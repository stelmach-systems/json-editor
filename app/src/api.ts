import { invoke } from "@tauri-apps/api/core";

export type Kind = "object" | "array" | "string" | "number" | "boolean" | "null" | "invalid";

export interface Row {
  parent: number | null;
  id: number;
  label: string | null;
  /** The row is an object member, so its label can be renamed. */
  hasKey: boolean;
  kind: Kind;
  preview: string;
  childCount: number | null;
  line: number;
  column: number;
}

export interface DiagnosticInfo {
  line: number;
  column: number;
  problem: string;
  repairable: boolean;
  node: number | null;
}

export const dialectNames = { json: "JSON", jsonc: "JSONC", json5: "JSON5", jsonl: "JSON Lines", yaml: "YAML", toml: "TOML", xml: "XML" };
export type Dialect = keyof typeof dialectNames;

export type SourceFormat = "yaml" | "toml" | "xml";
export const isSource = (d?: Dialect): d is SourceFormat => d === "yaml" || d === "toml" || d === "xml";
export interface DocInfo {
  indent: string;
  dialect: Dialect;
  id: number;
  path: string | null;
  bytes: number;
  nodeCount: number;
  lineCount: number;
  wraps: [number,number][];
  parseMs: number;
  diagnosticCount: number;
  warningCount: number;
  diagnostics: DiagnosticInfo[];
  root: Row | null;
  editable: boolean;
  treeEditable: boolean;
  stateId: number;
  canUndo: boolean;
  canRedo: boolean;
  focus: number | null;
  revision: number;
}

export interface Opened {
  info: DocInfo;
  /** Full text for the editor; null when the document is read-only. */
  text: string | null;
}

export type TransformKind = "format" | "minify" | "repair";

export interface Transformed {
  text: string;
  fixed: number;
  remaining: number;
}

export interface Crumb {
  id: number;
  label: string;
}

export interface PathFormats {
  jsonPath: string;
  jq: string;
  pointer: string;
  js: string;
}

export type HistoryAction = "undo" | "redo";
export type DropPosition = "before" | "after" | "inside";
export type TreeOp =
  | { op: "repair" }
  | { op: "layout"; minify: boolean; indent?: string }
  | { op: "merge"; node: number; before?: number | null; key?: string | null; value: string; replace: boolean }
  | { op: "transfer"; source: number; revision: number; from: number | null; to: number; line: boolean; replace: boolean; before?: number | null }
  | { op: "bulk"; operation: BulkOp }
  | { op: "add"; node: number; key: string | null; value: string }
  | { op: "move"; nodes: number[]; target?: number; placement: DropPosition | "up" | "down" }
  | { op: "remove"; nodes: number[] }
  | { op: "setValue"; node: number; text: string }
  | { op: "renameKey"; node: number; name: string }
  | { op: "duplicate"; node: number };

/** A replacement in UTF-16 units, ready for the editor. */
export interface TextEdit {
  from: number;
  to: number;
  insert: string;
}

export const openDocument = (path: string, draft?: string, raw?: string | null, baseline?: string, dialect?: Dialect) =>
  invoke<Opened>("open_document", { path, draft, raw, baseline, dialect });
export const newDocument = (text: string, dialect?: Dialect) => invoke<Opened>("new_document", { text, dialect });
export const setDialect = (doc: number, revision: number, dialect: Dialect) =>
  invoke<DocInfo>("set_dialect", { doc, revision, dialect });
export const closeDocument = (doc: number) => invoke<void>("close_document", { doc });
export const setText = (doc: number, text: string) => invoke<DocInfo>("set_text", { doc, text });
type SaveResult = { status: "saved"; path: string; history: boolean } | { status: "conflict"; observed: string };
export const saveDocument = (doc: number, text: string | null, path: string | null, approved?: string) =>
  invoke<SaveResult>("save_document", { doc, text, path, approved });
export const transform = (text: string, kind: TransformKind, indent?: string, prefix?: string, dialect: Dialect = "json") =>
  invoke<Transformed>("transform", { text, kind, indent, prefix, dialect });
export const pathAt = (doc: number, line: number, column: number) => invoke<Crumb[]>("path_at", { doc, line, column });
export const fetchLines = (doc: number, revision: number, first: number, count: number) => invoke<string[]>("lines", { doc, revision, first, count });
export const fetchPath = (doc: number, node: number) => invoke<Crumb[]>("node_path", { doc, node });
export const pathFormats = (doc: number, node: number) => invoke<PathFormats>("path_formats", { doc, node });
export const nodeText = (doc: number, node: number) => invoke<string>("node_text", { doc, node });
export const treeEdit = (doc: number, revision: number, op: TreeOp) =>
  invoke<{ edits: TextEdit[]; focus: number | null }>("tree_edit", { doc, revision, op });
export const nodeRow = (doc: number, revision: number, node: number) =>
  invoke<Row>("node_row", { doc, revision, node });
export const siblingRange = (doc: number, revision: number, first: number, last: number) =>
  invoke<number[]>("sibling_range", { doc, revision, first, last });
export const loadSession = <T>() => invoke<{ session: T | null; recovered: boolean; skipped: number }>("load_session");
export const saveSession = (data: string) => invoke<void>("save_session", { data });
export const initialPath = () => invoke<string | null>("initial_path");

export interface Hit {
  id: number;
  path: string;
  inKey: boolean;
  kind: Kind | "line";
  preview: string;
  line: number;
  column: number;
}

export interface SearchResult {
  mode: "text" | "path";
  total: number;
  hits: Hit[];
  error: string | null;
}

export type SearchArea = { selection: [number, number] } | { node: number };
export type Scope = "paths" | "auto" | "all" | "keys" | "values";
export const search = (doc: number, query: string, scope: Scope, area: SearchArea | null) =>
  invoke<SearchResult>("search", { doc, query, options: { scope, ...area } });
export const extract = (doc: number, query: string) => invoke<string>("extract", { doc, query });

export interface DiffRow {
  noEol: [boolean, boolean];
  insertion: [number, number | null] | null;
  lineInsert: number | null;
  kind: "added" | "removed" | "changed";
  before: Hit | null;
  after: Hit | null;
}

export interface DiffResult {
  linesOnly: "invalid" | "duplicates" | "source" | null;
  revisions: [number, number];
  rows: DiffRow[];
  added: number;
  removed: number;
  changed: number;
  ranges: [number, number][];
  positional: boolean;
}

/** Structural differences that turn document `before` into `after`. */
export const compare = (before: number, after: number, textual: boolean, offset: number) => invoke<DiffResult>("compare", { before, after, textual, offset });

export interface Version {
  changes: number | null;
  /** Time of the save in milliseconds since 1970; identifies the version. */
  at: number;
  bytes: number;
}

/** Copies kept from earlier saves of a file, newest first. */
export const listVersions = (path: string) => invoke<Version[]>("list_versions", { path });
export const openDisk = (doc: number) => invoke<Opened>("open_disk", { doc });
export const openVersion = (path: string, at: number) => invoke<Opened>("open_version", { path, at });

export type TreeStats = Record<"objects" | "arrays" | "strings" | "numbers" | "booleans" | "nulls" |
  "keys" | "depth" | "longestArray" | "widestObject", number> & { fields: [string,number,number,number][]; largest: [number,number][] };
export const treeStats = (doc: number, revision: number) => invoke<TreeStats>("tree_stats", { doc, revision });

export interface TreeItem {
  row: Row;
  depth: number;
  key: string;
  expanded: boolean;
  matched: boolean;
}
export interface TreePage {
  rows: TreeItem[];
  total: number;
  matches: number;
  expanded: string[];
  target: number | null;
}
export const treePage = (doc: number, revision: number, view: { expanded: string[]; filter: string }, first: number, limit: number, reveal: number | null) =>
  invoke<TreePage>("tree_page", { doc, revision, view, first, limit, reveal });
export const changeLarge = (doc: number, revision: number, op: TreeOp | null, snapshot: number | null, direction?: HistoryAction) =>
  invoke<DocInfo>("change_large", { doc, revision, op, snapshot, direction });
export const snapshotText = (doc: number) => invoke<string>("snapshot_text", { doc });
export const openGit = (doc: number) => invoke<Opened>("open_git", { doc });

export interface TableQuery {
  node: number | null;
  filters: Record<string, string>;
  sort: string | null;
  desc: boolean;
}
export interface TablePage {
  columns: string[];
  total: number;
  rows: [number, Row, (string | null)[]][];
}
export const table = (doc: number, query: TableQuery, first: number, file: string | null = null) =>
  invoke<TablePage>("table", { doc, query, first, export: file });
export interface Issue {
  pointer: string;
  keyword: string;
  constraint: string | null;
  message: string;
  hit: Hit;
}
export const validateSchema = (doc: number, path: string) => invoke<Issue[]>("validate_schema", { doc, path });

export const nodeKey = (doc: number, node: number) => invoke<string>("node_key", { doc, node });
export const setMenuLanguage = (polish: boolean) => invoke<void>("set_menu_language", { polish });

export interface Preview {
  value: string;
  json: string | null;
  decoded: string | null;
  binary: number | null;
  header: string | null;
  claims: string | null;
}

export const inspectValue = (doc: number, revision: number, node: number) =>
  invoke<Preview>("inspect_value", { doc, revision, node });

export interface AppDetails {
  version: string;
  build: string;
  project: string;
  sourceBuild: boolean;
  preview: boolean;
  verified: Release | null;
  author: string;
  license: string;
}

export interface Release {
  version: string;
  published: string;
  notes: string;
  size: number;
}

export const appDetails = () => invoke<AppDetails>("app_details");
export const openProject = () => invoke<void>("open_project");
export interface SourceCheck {
  kind: "source";
  version: string;
  build: string;
  comparison: "newer" | "current" | "ahead";
}
type UpdateCheck =
  | SourceCheck
  | { kind: "binary"; release: Release | null };
export const checkUpdate = () => invoke<UpdateCheck>("check_update");
export const downloadUpdate = (version: string) => invoke<void>("download_update", { version });
export const installUpdate = (version: string) => invoke<void>("install_update", { version });
export const cancelUpdate = () => invoke<void>("cancel_update");
export const revealUpdate = () => invoke<void>("reveal_update");

export type Place = { line: number; column: number };
export type ViewState = { map?:boolean; watchGit?:boolean; cursor?: Place; pins?: string[]; expanded?: string[]; filter?: string; treeOnly?: boolean; schema?: string | null };
export const takeFiles = () => invoke<string[]>("take_files");
export const openLink = (url: string) => invoke<void>("open_link", { url });

export type BulkOp =
  | { kind: "sortKeys" | "sortArray" | "stripNull" | "unique"; desc: boolean; field: string; node: number }
  | { kind: "replace"; query: string; replacement: string; scope: string; sensitive: boolean; regex: boolean; selection?: [number,number]; single?: number };
export interface BulkSample { count: number; rows: [number,number,string,string][]; valid: boolean; protected: boolean }
export const previewBulk = (doc: number, revision: number, operation: BulkOp) =>
  invoke<BulkSample>("preview_bulk", { doc, revision, operation });
