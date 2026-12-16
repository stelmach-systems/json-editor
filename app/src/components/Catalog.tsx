import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, Search } from "lucide-react";
import type { Strings } from "../i18n";
import { Button } from "./ui";

type Entry = [number,string,string,string,boolean];
export function Catalog({t,select}:{t:Strings;select:(path:string)=>void}) {
  const [items,setItems] = useState<Entry[]>([]);
  const [term,setTerm] = useState("");
  const [offset,setOffset] = useState(0);
  const [busy,setBusy] = useState(false);
  const [error,setError] = useState("");
  useEffect(()=>{
    let stale=false;
    invoke<Entry[]>("schema_catalog").then(entries=>{if (!stale) setItems(entries);},e=>setError(String(e)));
    return ()=>{stale=true;};
  },[]);
  const query=term.trim().toLowerCase();
  const matches=items.filter(([,name,url,files])=>!query || (name+" "+files+" "+url).toLowerCase().includes(query));
  async function pick([index,,,,cached]:Entry){
    setBusy(true);setError("");
    try {
      select(await invoke<string>("use_schema",{index,download:!cached}));
    } catch (e) {setError(String(e));} finally {setBusy(false);}
  }
  return <section className="flex min-h-0 flex-col text-xs">
    <label className="flex items-center gap-2 border-b border-border p-3">
      <Search size={14}/><input autoFocus className="selectable flex-1 outline-none" placeholder={t.catalogSearch} value={term} onChange={e=>{setTerm(e.target.value); setOffset(0);}}/>
      <span>{matches.length} / {items.length}</span>
    </label>
    <p className="p-3 text-muted">{t.catalogNote}</p>
    {error && <p role="alert" className="selectable break-all px-3 text-danger">{error.slice(0,500)}</p>}
    {matches.length>100 && <div className="flex items-center gap-2 px-3 pb-2">
      <span className="mr-auto">{offset+1}–{Math.min(offset+100,matches.length)}</span>
      <Button disabled={!offset} onClick={()=>setOffset(offset-100)}>{t.prev}</Button>
      <Button disabled={offset+100>=matches.length} onClick={()=>setOffset(offset+100)}>{t.next}</Button>
    </div>}
    <div key={offset+":"+query} className="max-h-[42vh] overflow-auto">
      {matches.slice(offset,offset+100).map(item=><div key={item[0]} className="flex items-center gap-2 border-t border-border px-3 py-1.5 hover:bg-panel">
        <div className="min-w-0 flex-1"><strong>{item[1]}</strong><p data-tip={item[2]} className="truncate text-muted">{item[2]}</p></div>
        <Button icon={item[4]?undefined:<Download size={13}/>} disabled={busy} onClick={()=>void pick(item)}>{item[4]?t.useCached:t.cacheSchema}</Button>
      </div>)}
    </div>
  </section>;
}
