import { useEffect, useRef, useState } from "react";
import { CheckCircle2, Download, ExternalLink, FolderOpen, LoaderCircle, RefreshCw, RotateCw, X } from "lucide-react";
import { appDetails, cancelUpdate, checkUpdate, downloadUpdate, openLink, openProject, revealUpdate, type AppDetails, type Release, type SourceCheck } from "../api";
import { formatBytes, type Lang, type Strings } from "../i18n";
import icon from "../../src-tauri/icons/128x128.png";
import { Button } from "./ui";

type Phase = SourceCheck | "idle" | "checking" | "current" | "available" | "downloading" | "verified" | "installing";

export function About({ t, lang, checkNow, install, close }: {
  install: (version: string) => Promise<void>;
  t: Strings; lang: Lang; checkNow: boolean; close: () => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const started = useRef(false);
  const [details, setDetails] = useState<AppDetails | null>(null);
  const [phase, setPhase] = useState<Phase>("idle");
  const [release, setRelease] = useState<Release | null>(null);
  const source = typeof phase === "object" ? phase : null;
  const canUpgrade = source?.comparison === "newer";
  const [checked, setChecked] = useState<Date | null>(null);
  const [error, setError] = useState("");
  const installing = phase === "installing";
  const busy = phase === "checking" || phase === "downloading" || installing;
  const apply = async () => {
    if (!release || phase !== "verified") return;
    setError("");
    setPhase("installing");
    try {
      await install(release.version);
    } catch (e) {
      setError(String(e));
      setPhase(["signature", "invalidBundle", "unavailable"].includes(String(e)) ? "available" : "verified");
    }
  };

  const check = async () => {
    setError("");
    setPhase("checking");
    setRelease(null);
    try {
      const result = await checkUpdate();
      setChecked(new Date());
      if (result.kind === "source") {
        setPhase(result);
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
      appDetails().then((info) => {
        setDetails(info);
        if (!checkNow && info.verified) {
          setRelease(info.verified);
          setPhase("verified");
        }
      }, () => setError("openFailed"));
      if (checkNow) void check();
    }
    return () => dialog.close();
  }, [checkNow]);

  const visitProject = () => {
    setError("");
    void openProject().catch(() => setError("openFailed"));
  };
  const dismiss = () => {
    if (installing) return;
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
        <Button disabled={installing} title={t.close} aria-label={t.close} icon={<X size={15} />} onClick={dismiss} />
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
            {(phase === "current" || source?.comparison === "current" || phase === "verified") && <CheckCircle2 size={15} className="text-ok" />}
            {typeof phase === "object" ? t.sourceStatus[phase.comparison] : t.updateStatus[phase]} {release?.version}
          </h3>
          {phase === "idle" && !error && <p className="text-xs leading-5 text-muted">{details?.sourceBuild ? t.sourceCheck : t.manualCheck}</p>}
          {source && <p className="selectable text-xs leading-5 text-muted">GitHub · main · {source.version} · {t.buildNumber} {source.build}</p>}
          {details?.preview && <p className="text-xs leading-5 text-muted">{t.previewChannel}</p>}
          {phase === "verified" && <p className="text-xs leading-5">{t.installHint}</p>}
          {canUpgrade && <p className="text-xs leading-5">{t.sourceInstall}</p>}
          {checked && (phase === "current" || source) && <p className="text-xs text-muted">{t.checkedAt} {checked.toLocaleString(lang)}</p>}
          {release && <p className="text-xs text-muted">{release.published} · {formatBytes(release.size, lang)} · DMG</p>}
        </div>
        {release?.notes && <p className="selectable max-h-36 overflow-auto rounded-md border border-border bg-bg p-3 text-xs leading-5 whitespace-pre-wrap break-words">{release.notes}</p>}
        {error && <p role="alert" className="text-xs leading-5 text-danger">{t.updateErrors[error] ?? t.updateErrors.unavailable}</p>}
        <div className="flex flex-wrap justify-end gap-2">
          {details?.sourceBuild && !busy && <Button icon={<ExternalLink size={14} />} variant={canUpgrade ? "primary" : "ghost"} onClick={() => void openLink(details.project + "/releases").catch(() => setError("openFailed"))}>{t.viewReleases}</Button>}
          {installing ? null : busy ? <Button onClick={() => void cancelUpdate()}>{t.cancel}</Button> : phase === "verified" ?
            <>
              <Button icon={<FolderOpen size={14} />} onClick={() => void reveal()}>{t.showFinder}</Button>
              <Button icon={<RotateCw size={14} />} variant="primary" onClick={() => void apply()}>{t.installRestart}</Button>
            </>
            : phase === "available" ? <>
              <Button onClick={close}>{t.later}</Button>
              <Button icon={<Download size={14} />} variant="primary" onClick={() => void download()}>{error ? t.tryAgain : t.download}</Button>
            </> : <Button icon={<RefreshCw size={14} />} variant={canUpgrade ? "ghost" : "primary"} onClick={() => void check()}>{error ? t.tryAgain : t.checkUpdates}</Button>}
        </div>
      </section>
    </dialog>
  );
}
