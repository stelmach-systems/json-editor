import { useEffect, useRef, useState } from "react";
import type { Row, TreeOp } from "../api";
import type { Strings } from "../i18n";
import { Button } from "./ui";

export function AddMember({ replace, row, t, submit, close }: {
  replace?: boolean;
  row: Row;
  t: Strings;
  submit: (op: TreeOp) => Promise<void>;
  close: () => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const object = !replace && row.kind === "object";
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [asText, setAsText] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const title = replace ? t.changeType : object ? t.addField : t.addItem;
  const field = "selectable w-full rounded-md border border-border bg-bg px-2 py-1.5 font-mono text-text";
  useEffect(() => {
    const dialog = box.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  const save = async () => {
    if (busy) return;
    setBusy(true);
    try {
      if (replace) await submit({ op:"merge", node:row.id, value:asText ? JSON.stringify(value) : value.trim(), replace:true });
      else await submit({ op: "add", node: row.id, key: object ? name : null, value: asText ? JSON.stringify(value) : value });
      close();
    } catch (e) {
      setError(t.treeErrors[String(e)] ?? String(e));
      setBusy(false);
    }
  };
  return (
    <dialog ref={box} aria-label={title} onCancel={(e) => { e.preventDefault(); if (!busy) close(); }}
      className="m-auto w-[420px] max-w-[90vw] rounded-xl border border-border bg-raised p-5 text-text shadow-2xl backdrop:bg-black/25">
      <form className="flex flex-col gap-3" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <h2 className="truncate text-sm font-semibold">{title} · <span className="font-mono text-muted">{row.label ?? "$"}</span></h2>
        {object && <label className="space-y-1 text-xs text-muted">{t.fieldName}
          <input className={field} spellCheck={false} value={name} onChange={(e) => setName(e.target.value)} />
        </label>}
        <div className="flex items-center justify-between">
          <span className="text-xs text-muted">{t.fieldValue}</span>
          <div className="flex gap-0.5 rounded-md bg-panel p-0.5">
            {[false, true].map((text) => <button type="button" tabIndex={object ? 0 : -1} key={String(text)} aria-pressed={text === asText}
              className="rounded px-2 py-0.5 text-xs aria-pressed:bg-accent-soft aria-pressed:text-accent"
              onClick={() => { setAsText(text); setError(""); }}>{text ? t.stringMode : "JSON"}</button>)}
          </div>
        </div>
        {replace && <div className="flex flex-wrap gap-1">
          {Object.entries({object:"{}",array:"[]",number:"0",string:'""',boolean:"true",null:"null"}).map(([k,v]) =>
            <Button type="button" className="bg-panel" key={k} onClick={() => {setAsText(false);setValue(v);}}>{k}</Button>)}
        </div>}
        <textarea autoFocus={!object} rows={4} aria-label={t.fieldValue} className={field} spellCheck={false}
          placeholder={asText ? t.stringMode : 'null, true, 42, "abc", [], {}'} value={value}
          onChange={(e) => { setValue(e.target.value); setError(""); }}
          onKeyDown={(e) => { if (e.key === "Enter" && e.metaKey) { e.preventDefault(); void save(); } }} />
        {error && <p role="alert" className="text-xs text-danger">{error}</p>}
        <div className="flex justify-end gap-2">
          <Button disabled={busy} type="button" onClick={close}>{t.cancel}</Button>
          <Button type="submit" variant="primary" disabled={busy || (!asText && !value.trim())}>{replace ? t.replaceValue : t.add} <kbd className="font-sans opacity-80">⌘↵</kbd></Button>
        </div>
      </form>
    </dialog>
  );
}
