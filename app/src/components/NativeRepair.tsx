import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Strings } from "../i18n";
import { Button } from "./ui";

type Page={count:number;rows:[number,number,string,string,string,string][]};
export function NativeRepair({doc,revision,t,apply,close}:{
  doc:number;revision:number;t:Strings;apply:()=>Promise<void>;close:()=>void;
}) {
  const box=useRef<HTMLDialogElement>(null);
  const [offset,setOffset]=useState(0);
  const [page,setPage]=useState<Page>();
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState("");
  useEffect(()=>{const modal=box.current!;modal.showModal();return ()=>modal.close();},[]);
  useEffect(()=>{
    let stale=false;
    setPage(undefined);
    invoke<Page>("preview_repairs",{doc,revision,offset}).then(result=>{if(!stale)setPage(result);},()=>{if(!stale)setError(t.treeBusy);});
    return ()=>{stale=true;};
  },[doc,revision,offset,t]);
  return <dialog ref={box} onCancel={e=>{e.preventDefault();if(!busy)close();}} className="m-auto w-[940px] max-w-[94vw] rounded-xl border border-border bg-raised text-text shadow-xl backdrop:bg-black/25">
    <header className="p-3"><strong>{t.preview}</strong><p className="mt-1 text-xs text-muted">{t.nativeRepairHelp}</p></header>
    <div className="grid grid-cols-2 border-y border-border bg-panel p-2 text-xs"><span>{t.beforeRepair}</span><span>{t.afterRepair}</span></div>
    <div className="selectable max-h-[50vh] overflow-auto font-mono text-xs">
      {page?.rows.map(([line,col,left,before,after,right],i)=><div key={i} className="grid grid-cols-2 gap-3 border-b border-border p-2 whitespace-pre-wrap break-all">
        <span><b className="mr-2 text-muted">{line+1}:{col+1}</b>{left}<mark className="bg-danger/15 text-danger">{before || "▏"}</mark>{right}</span>
        <span>{left}<mark className="bg-ok/15 text-ok">{after || "▏"}</mark>{right}</span>
      </div>)}
    </div>
    <footer className="flex items-center gap-2 p-3 text-xs">
      <span className="mr-auto">{error || (page ? page.count ? (offset+1)+"–"+(offset+page.rows.length)+" / "+page.count : t.noChanges : t.checking)}</span>
      <Button disabled={!offset||busy} onClick={()=>setOffset(offset-100)}>{t.prev}</Button>
      <Button disabled={!page||offset+100>=page.count||busy} onClick={()=>setOffset(offset+100)}>{t.next}</Button>
      <Button disabled={busy} onClick={close}>{t.cancel}</Button>
      <Button variant="primary" disabled={!page?.count||busy||!!error} onClick={async()=>{
        setBusy(true);
        try{await apply();close();}catch(e){setError(t.treeErrors[String(e)]??String(e));setBusy(false);}
      }}>{t.apply}</Button>
    </footer>
  </dialog>;
}
