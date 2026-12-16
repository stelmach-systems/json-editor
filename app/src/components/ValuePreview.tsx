import { useEffect, useRef, useState } from "react";
import { Copy, FilePlus, LockKeyhole, X } from "lucide-react";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openLink, transform, type Preview } from "../api";
import type { Strings } from "../i18n";
import { highlight } from "./highlight";
import { Button } from "./ui";

function unixTime(value: string) {
  if (!/^-?\d{1,15}(\.\d+)?$/.test(value)) return null;
  const n = Number(value);
  return { n, ms: Math.abs(n) >= 1e11 };
}

// Only literal colours. Never pass arbitrary document text to a CSS property.
function asColour(value: string) {
  if (!/^(?:#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})|(?:rgb|hsl)a?\([\d.,%+\- /]+\))$/i.test(value)) return null;
  return CSS.supports("color", value) ? value : null;
}

export function ValuePreview({ t, data, close, openJson, writeBack }: {
  t: Strings;
  data: Preview;
  writeBack?: (value: string) => Promise<void>;
  close: () => void;
  openJson: (text: string) => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const text = data.value.trim();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(data.json ?? "");
  const [busy, setBusy] = useState(false);
  const apply = async () => {
    if (!writeBack || busy) return;
    setBusy(true);
    try {
      await transform(draft, "minify");
      await writeBack(draft);
      close();
    } catch (e) { setFeedback(e === "invalid" ? t.invalidDocument : t.treeBusy); }
    finally { setBusy(false); }
  };
  const colour = asColour(text);
  const unix = unixTime(text);
  const [ms, setMs] = useState(unix?.ms ?? false);
  const date = unix && new Date(unix.n * (ms ? 1 : 1000));
  const [feedback, setFeedback] = useState("");
  useEffect(() => {
    const dialog = box.current!;
    dialog.showModal();
    return () => dialog.close();
  }, []);
  const copy = async (value: string) => {
    try { await writeText(value); setFeedback(t.copied); }
    catch { setFeedback(t.copyFailed); }
  };
  const block = (label: string, value: string, json = false) => (
    <section className="overflow-hidden rounded-lg border border-border">
      <div className="flex items-center justify-between gap-2 bg-panel px-3 py-1 text-xs font-medium">
        <span>{label}</span>
        <Button title={t.copyValue} aria-label={t.copyValue} icon={<Copy size={14} />} onClick={() => void copy(value)} />
      </div>
      <pre className="selectable max-h-[34vh] overflow-auto bg-bg p-3 font-mono text-xs leading-5 whitespace-pre-wrap break-all">
        {json && value.length < 24000 ? highlight(value) : value || '""'}
      </pre>
    </section>
  );
  return (
    <dialog ref={box} aria-label={t.inspect} onCancel={close}
      className="m-auto max-h-[85vh] w-[580px] max-w-[94vw] rounded-xl border border-border bg-raised text-text shadow-2xl backdrop:bg-black/25">
      <div className="flex max-h-[85vh] flex-col">
        <header className="flex items-center justify-between border-b border-border px-4 py-2.5">
          <h2 className="text-sm font-semibold">{t.inspect}</h2>
          <Button icon={<X size={15} />} title={t.close} aria-label={t.close} onClick={close} />
        </header>
        <div className="flex min-h-0 flex-col gap-3 overflow-auto p-4 [&>*]:shrink-0">
          {data.header && data.claims && <>
            <p className="text-xs text-warn">{t.jwtWarning}</p>
            {block(t.jwtHeader, data.header, true)}
            {block(t.jwtClaims, data.claims, true)}
          </>}
          {colour && <section className="flex overflow-hidden rounded-lg border border-border">
            <div className="w-24" style={{ backgroundColor: colour }} />
            <div className="selectable p-3"><p className="text-xs text-muted">{t.colour}</p><code>{colour}</code></div>
          </section>}
          {unix && date && <section className="rounded-lg border border-border p-3">
            <div className="mb-2 flex items-center justify-between font-medium">
              <span>{t.timestamp}</span>
              <div className="rounded-md bg-panel p-0.5">
                {[false, true].map((v) => <button key={String(v)} type="button" aria-pressed={ms === v}
                  className="rounded px-2 py-1 text-xs aria-pressed:bg-accent-soft aria-pressed:text-accent"
                  onClick={() => setMs(v)}>{v ? t.milliseconds : t.seconds}</button>)}
              </div>
            </div>
            {Number.isFinite(date.getTime()) ? <div className="selectable space-y-1">
              <p>{date.toLocaleString()} · {Intl.DateTimeFormat().resolvedOptions().timeZone}</p>
              <p className="font-mono text-xs text-muted">UTC · {date.toISOString()}</p>
            </div> : <p>{t.dateRange}</p>}
          </section>}
          {/^https?:\/\/[^\s]+$/i.test(text) && <Button onClick={() => void openLink(text).catch(() => setFeedback(t.openFailed))}>{t.openLink}</Button>}
          {editing && <textarea spellCheck={false} aria-label={t.editEmbedded} autoFocus value={draft} onChange={(e) => setDraft(e.target.value)}
            className="selectable h-56 w-full rounded-md border border-border bg-bg p-2 font-mono text-xs" />}
          {!editing && data.json && block(data.decoded ? "Base64 → JSON" : t.embedded, data.json, true)}
          {data.decoded !== null && !data.json && !unix && !colour &&
            block(data.binary === null ? "Base64 → UTF-8" : t.binary(data.binary), data.decoded)}
          {!data.claims && block(t.fieldValue, data.value)}
        </div>
        <footer className="flex items-center justify-between gap-2 border-t border-border px-4 py-3">
          <span role="status" className="flex items-center gap-1.5 text-xs text-muted"><LockKeyhole size={13} />{feedback || t.localPreview}</span>
          {writeBack && data.json && !data.decoded && (editing
            ? <Button variant="primary" disabled={busy} onClick={() => void apply()}>{t.writeEmbedded}</Button>
            : <Button onClick={() => setEditing(true)}>{t.editEmbedded}</Button>)}
          {!editing && data.json && <Button variant="primary" icon={<FilePlus size={14} />} onClick={() => { close(); openJson(data.json!); }}>
            {t.openInTab}
          </Button>}
        </footer>
      </div>
    </dialog>
  );
}
