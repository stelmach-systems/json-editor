import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { X, ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "./ui";
import type { Strings } from "../i18n";

export function PageReader({path,t,close,status}:{path:string;status?:string;t:Strings;close:()=>void}) {
  const box = useRef<HTMLDialogElement>(null);
  const [index,setIndex] = useState(0);
  const [[bytes,offset,text],setPage] = useState<[number,number,string]>([0,0,""]);
  const max = Math.max(0, Math.ceil(bytes/65536)-1);
  useEffect(() => {
    const modal = box.current!;
    modal.showModal();
    return () => modal.close();
  },[]);
  useEffect(() => {
    let stale = false;
    invoke<[number,number,string]>("file_page",{path,index}).then(data => {
      if (!stale) setPage(data);
    }, e => { if (!stale) setPage([0,0,String(e)]); });
    return () => { stale = true; };
  },[path,index]);
  return <dialog ref={box} onCancel={close} className="m-auto w-[94vw] rounded-xl border border-border bg-raised text-text backdrop:bg-black/25">
    <header className="flex items-center gap-3 p-3">
      <strong role="status">{status ?? t.huge}</strong><span className="flex-1 truncate text-muted">{path}</span>
      <Button title={t.close} onClick={close}><X size={14}/></Button>
    </header>
    <pre tabIndex={0} key={offset} className="selectable h-[68vh] overflow-auto bg-bg p-3 font-mono text-xs whitespace-pre-wrap break-all">{text}</pre>
    <footer className="flex items-center gap-3 p-3">
      <Button title={t.prev} disabled={!index} onClick={() => setIndex(index-1)}><ChevronLeft size={14}/></Button>
      <input aria-label={t.offset} className="flex-1 accent-accent" type="range" min="0" max={max} value={index} onChange={e => setIndex(+e.target.value)}/>
      <Button title={t.next} disabled={index >= max} onClick={() => setIndex(index+1)}><ChevronRight size={14}/></Button>
      <span className="font-mono text-xs">{offset.toLocaleString()} / {bytes.toLocaleString()} B</span>
    </footer>
  </dialog>;
}
