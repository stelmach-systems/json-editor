import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { basicSetup } from "codemirror";
import { EditorView } from "@codemirror/view";
import { StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { toml } from "@codemirror/legacy-modes/mode/toml";
import { xml } from "@codemirror/lang-xml";
import { yaml } from "@codemirror/lang-yaml";
import { X } from "lucide-react";
import { Button } from "./ui";
import { look, colours } from "./Editor";
import { generate, convert, parseRequest } from "../convert";
import type { Strings } from "../i18n";

export type Operation = "url" | "jq" | "schemaGen" | "typescript" | "swift" | "yamlOut" | "yaml" | "toml" | "xml" | "csv";
const extensions: Partial<Record<Operation,string>> = {typescript:"ts",swift:"swift",yamlOut:"yaml"};
const limit = 10 * 1024 * 1024;
function check(text: string) {
  if (new TextEncoder().encode(text).length > limit) throw Error("tooLarge");
  return text;
}

export default function Exchange({ file, doc, mode, close, openResult, t }: {
  file?: string; doc?: number; mode: Operation; close: () => void; openResult: (s: string) => void; t: Strings;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const readId = useRef(0);
  const view = useRef<EditorView | null>(null);
  const [input, setInput] = useState(mode === "jq" ? "." : "");
  const [output, setOutput] = useState("");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const importing = mode === "yaml" || mode === "toml" || mode === "xml" || mode === "csv";
  const ext = extensions[mode] ?? "json";
  const fail = (e: unknown) => {
    const key = e instanceof Error ? e.message : String(e);
    if (key === "tooLarge") { setError(t.limitHint); return; }
    setError((["invalidUrl","invalidDocument","tooLarge","duplicateKeys","timedOut","schemaNumber","swiftUnion"] as string[]).includes(key) ? String(t[key as keyof Strings]) : key);
  };
  useEffect(() => {
    const modal = box.current!;
    modal.showModal();
    if (host.current) {
      const language = mode === "yaml" ? yaml() : mode === "toml" ? StreamLanguage.define(toml) : mode === "xml" ? xml() : [];
      view.current = new EditorView({ parent:host.current, extensions:[basicSetup, look, language, syntaxHighlighting(colours),
        EditorView.updateListener.of(u => { if (u.docChanged) setInput(u.state.doc.toString()); })] });
      view.current.focus();
      if (file) void load(file);
    }
    return () => { readId.current++; view.current?.destroy(); modal.close(); };
  }, [mode,file]);

  useEffect(() => {
    let stale = false;
    setError(""); setOutput("");
    if (mode === "url" || ((importing || mode === "jq") && !input.trim())) { setLoading(false); return; }
    setLoading(true);
    const timer = setTimeout(async () => {
      try {
        check(input);
        let text: string;
        if (mode === "csv" || mode === "toml" || mode === "yaml" || mode === "xml") text = convert(input,mode);
        else {
          const raw = await invoke<string>("exchange_json", { doc, query: mode === "jq" ? input : null });
          if (stale) return;
          text = mode === "jq" ? raw : generate(raw, mode);
        }
        setOutput(check(text));
      } catch (e) { if (!stale) fail(e); }
      finally { if (!stale) setLoading(false); }
    }, 300);
    return () => { stale = true; clearTimeout(timer); };
  }, [doc, input, mode, importing]);

  async function load(filePath?:string) {
    try {
      const path = filePath ?? await open({multiple:false});
      if (!path) return;
      const id = ++readId.current;
      const insert = await invoke<string>("read_import",{path});
      if (id !== readId.current) return;
      const v = view.current;
      if (v) v.dispatch({changes:{from:0,to:v.state.doc.length,insert}});
    } catch (e) { fail(e); }
  }
  async function download() {
    setLoading(true); setError(""); setOutput("");
    try { setOutput(await invoke<string>("fetch_json",parseRequest(input))); }
    catch (e) { fail(e); } finally { setLoading(false); }
  }
  async function exportFile(source = false) {
    try {
      const path = await save({defaultPath:source ? "source." + mode : "result."+ext});
      if (path) await invoke("export_result",{path,text:source ? check(input) : output});
    } catch (e) { fail(e); }
  }
  return <dialog ref={box} onCancel={close} className="m-auto w-[930px] max-w-[94vw] rounded-xl border border-border bg-raised text-text shadow-2xl backdrop:bg-black/30">
    <header className="flex items-center gap-2 border-b border-border bg-panel px-3 py-2">
      <strong className="mr-auto">{t[mode]}</strong>
      {importing && <>
        <Button onClick={() => void load()}>{t.open}</Button>
        <Button disabled={!input} onClick={() => void exportFile(true)}>{t.saveSource}</Button>
      </>}
      <Button title={t.close} onClick={close}><X size={14}/></Button>
    </header>
    {(mode === "jq" || mode === "url") && <div className="flex gap-2 border-b border-border px-3 py-2">
      <input autoFocus aria-label={t.inputData} value={input} disabled={mode === "url" && loading} spellCheck={false}
        className="selectable min-w-0 flex-1 rounded border border-border bg-bg px-2 font-mono text-sm" placeholder={mode === "url" ? "https://…" : ".items[]"}
        onChange={e => setInput(e.target.value)}/>
      {mode === "url" && <Button disabled={!input || loading} onClick={download}>{t.fetchJson}</Button>}
    </div>}
    <div className="flex h-[48vh] min-h-0 bg-bg">
      {importing && <div ref={host} className="min-w-0 flex-1 overflow-hidden border-r border-border"/>}
      <pre aria-label={t.outputData} className={"selectable min-w-0 flex-1 overflow-auto p-3 font-mono text-xs whitespace-pre-wrap break-all " + (error ? "text-danger" : "")}>{error || (loading ? t.checking : output.length > 80000 ? output.slice(0,80000)+"…" : output)}</pre>
    </div>
    <footer className="flex items-center gap-2 border-t border-border px-3 py-2">
      <span className="mr-auto text-xs text-muted">{output.length > 80000 ? t.outputTruncated : mode === "jq" ? t.jqHelp : mode === "url" ? t.importOptions : importing ? t.importHelp : t.limitHint}</span>
      <Button disabled={!output} onClick={() => void exportFile()}>{t.exportFile}</Button>
      {ext === "json" && <Button variant="primary" disabled={!output} onClick={() => { openResult(output); close(); }}>{t.openInTab}</Button>}
    </footer>
  </dialog>;
}
