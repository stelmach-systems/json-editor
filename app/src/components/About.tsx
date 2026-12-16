import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Download, ExternalLink, FolderOpen, LoaderCircle, RefreshCw, X } from "lucide-react";
import { appDetails, cancelUpdate, checkUpdate, downloadUpdate, openProject, revealUpdate, type AppDetails, type Release } from "../api";
import { formatBytes, type Lang, type Strings } from "../i18n";
import icon from "../../src-tauri/icons/128x128.png";
import { Button } from "./ui";

type Phase = "sourceCurrent" | "sourceNewer" | "idle" | "checking" | "current" | "available" | "downloading" | "verified";

export function About({ t, lang, checkNow, close }: {
  t: Strings; lang: Lang; checkNow: boolean; close: () => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const started = useRef(false);
  const [details, setDetails] = useState<AppDetails | null>(null);
  const [phase, setPhase] = useState<Phase>("idle");
  const [release, setRelease] = useState<Release | null>(null);
  const [sourceVersion, setSourceVersion] = useState("");
  const [checked, setChecked] = useState<Date | null>(null);
  const [error, setError] = useState("");
  const busy = phase === "checking" || phase === "downloading";

  const check = async () => {
    setError("");
    setPhase("checking");
    setSourceVersion("");
    setRelease(null);
    try {
      const result = await checkUpdate();
      setChecked(new Date());
      if (result.kind === "source") {
        setSourceVersion(result.version);
        setPhase(result.newer ? "sourceNewer" : "sourceCurrent");
      } else {
        setRelease(result.release);
        setPhase(result.release ? "available" : "current");
      }
    } catch (e) {
      setPhase("idle");
      if (e !== "cancelled") setError(String(e));
    }
  };

  const download = async () => {
    if (!release) return;
    setError("");
    setPhase("downloading");
    try {
      await downloadUpdate(release.version);
      setPhase("verified");
    } catch (e) {
      setPhase("available");
      if (e !== "cancelled") setError(String(e));
    }
  };

  useEffect(() => {
    const dialog = box.current!;
    dialog.showModal();
    if (!started.current) {
      started.current = true;
      appDetails().then(setDetails, () => setError("openFailed"));
      if (checkNow) void check();
    }
    return () => dialog.close();
  }, [checkNow]);

  const visitProject = () => {
    setError("");
    void openProject().catch(() => setError("openFailed"));
  };
  const dismiss = () => {
    if (busy) void cancelUpdate();
    close();
  };
  const reveal = async () => {
    setError("");
    try { await revealUpdate(); }
    catch (e) {
      setError(String(e));
      if (e !== "openFailed") setPhase("available");
    }
  };
  return (
    <dialog ref={box} aria-label={t.about} onCancel={(event) => { event.preventDefault(); dismiss(); }}
      className="m-auto max-h-[88vh] w-[460px] max-w-[94vw] overflow-auto rounded-xl border border-border bg-raised text-text shadow-2xl backdrop:bg-black/25">
      <header className="flex items-center justify-between border-b border-border px-4 py-2.5">
        <h2 className="text-sm font-semibold">{t.about}</h2>
        <Button title={t.close} aria-label={t.close} icon={<X size={15} />} onClick={dismiss} />
      </header>
      <div className="flex items-center gap-4 px-5 pt-5 pb-4">
        <img src={icon} width={66} height={66} alt="" />
        <div>
          <div className="text-lg font-semibold">JSON Editor</div>
          {details && <div className="selectable mt-0.5 text-xs text-muted">{t.installed} {details.version} · {t.buildNumber} {details.build}</div>}
          <div className="mt-1 text-xs text-muted">Apple Silicon · macOS 15+</div>
        </div>
      </div>
      {details && <dl className="grid grid-cols-[auto_1fr] items-center gap-x-6 gap-y-2 px-5 pb-5 text-xs">
        <dt className="text-muted">{t.author}</dt>
        <dd><button type="button" className="inline-flex items-center gap-1 text-accent hover:underline" data-tip={details.project}
          onClick={visitProject}>{details.author} / json-editor <ExternalLink size={12} /></button></dd>
        <dt className="text-muted">{t.license}</dt><dd>{details.license}</dd>
      </dl>}
      <section className="space-y-3 border-t border-border bg-panel px-5 py-4">
        <div role="status" className="space-y-1">
          <h3 className="flex items-center gap-2 font-medium">
            {busy && <LoaderCircle size={15} className="motion-safe:animate-spin" />}
            {(phase === "current" || phase === "sourceCurrent" || phase === "verified") && <CheckCircle2 size={15} className="text-ok" />}
            {t.updateStatus[phase]} {release && ["available", "downloading", "verified"].includes(phase) && release.version}
          </h3>
          {phase === "idle" && !error && <p className="text-xs leading-5 text-muted">{details?.sourceBuild ? t.sourceCheck : t.manualCheck}</p>}
          {sourceVersion && <p className="text-xs leading-5 text-muted">GitHub · main · {sourceVersion}{phase === "sourceNewer" && <> — {t.sourceInstall}</>}</p>}
          {checked && (phase === "current" || sourceVersion) && <p className="text-xs text-muted">{t.checkedAt} {checked.toLocaleString(lang)}</p>}
          {release && <p className="text-xs text-muted">{release.published} · {formatBytes(release.size, lang)} · DMG</p>}
        </div>
        {release?.notes && <p className="selectable max-h-36 overflow-auto rounded-md border border-border bg-bg p-3 text-xs leading-5 whitespace-pre-wrap break-words">{release.notes}</p>}
        {error && <p role="alert" className="text-xs leading-5 text-danger">{t.updateErrors[error] ?? t.updateErrors.unavailable}</p>}
        <div className="flex justify-end gap-2">
          {sourceVersion && <Button icon={<ExternalLink size={14} />} variant={phase === "sourceNewer" ? "primary" : "ghost"} onClick={visitProject}>{t.viewSource}</Button>}
          {busy ? <Button onClick={() => void cancelUpdate()}>{t.cancel}</Button> : phase === "verified" ?
            <Button icon={<FolderOpen size={14} />} variant="primary" onClick={() => void reveal()}>{t.showFinder}</Button>
            : phase === "available" ? <>
              <Button onClick={close}>{t.later}</Button>
              <Button icon={<Download size={14} />} variant="primary" onClick={() => void download()}>{error ? t.tryAgain : t.download}</Button>
            </> : <Button icon={<RefreshCw size={14} />} variant={phase === "sourceNewer" ? "ghost" : "primary"} onClick={() => void check()}>{error ? t.tryAgain : t.checkUpdates}</Button>}
        </div>
      </section>
    </dialog>
  );
}
