import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { position, rowCount, visualRow } from "../rows";
import type { DocInfo } from "../api";
import type { Strings } from "../i18n";

export function MiniMap({info, t, matches, git, reveal, expanded, viewport}:{
  info:DocInfo; t:Strings; matches:number[]; git:[number,number][]; expanded:boolean;
  reveal:(line:number,column:number)=>void; viewport:[number,number];
}) {
  const canvas=useRef<HTMLCanvasElement>(null);
  const rows=Math.max(1,rowCount(info.lineCount,info.wraps));
  useEffect(()=>{
    const target=canvas.current;
    if (!expanded || !target) return;
    let stale=false;
    let observer: MutationObserver | undefined;
    const timer=setTimeout(()=>{
      invoke<number[][]>("miniature",{doc:info.id,revision:info.revision}).then(data=>{
        if(stale) return;
        function draw() {
          if (!target) return;
          const ctx=target.getContext("2d");
          if(!ctx) return;
          const style=getComputedStyle(target);
          const colors=["","--syn-punct","--syn-string","--syn-number","--syn-key"].map(c=>style.getPropertyValue(c));
          target.width=96;
          target.height=Math.max(1,data.length*3);
          data.forEach((row,y)=>row.forEach((type,x)=>{
            if (!type) return;
            ctx.fillStyle=colors[type];
            ctx.fillRect(x,y*3,1,2);
          }));
        }
        draw();
        observer=new MutationObserver(draw);
        observer.observe(document.documentElement,{attributes:true,attributeFilter:["data-theme"]});
      },()=>{});
    },140);
    return ()=>{stale=true;clearTimeout(timer);observer?.disconnect();};
  },[expanded,info.id,info.revision]);
  const jump=(row:number)=>{
    const point=position(info.wraps, Math.max(0,Math.min(rows-1,row)));
    reveal(point.line,point.column);
  };
  const full=expanded ? "w-16" : "w-2";
  return <aside aria-label={t.overview} className={"absolute inset-y-0 right-0 overflow-hidden border-l border-border bg-panel "+full}>
    <div className="relative w-full" style={{height:expanded ? "min(100%,"+Math.max(4,rows*3)+"px)" : "100%"}}>
      {expanded && <>
        <canvas aria-label={t.overview} ref={canvas} className="h-full w-full cursor-pointer touch-none opacity-65" role="slider" tabIndex={0}
          aria-valuemin={1} aria-valuemax={rows} aria-valuenow={Math.min(rows,viewport[0]+1)}
          onPointerDown={e=>{ e.currentTarget.setPointerCapture(e.pointerId);jump(Math.floor(e.nativeEvent.offsetY*rows/e.currentTarget.clientHeight)); }}
          onPointerMove={e=>{ if(e.currentTarget.hasPointerCapture(e.pointerId)) jump(Math.floor(e.nativeEvent.offsetY*rows/e.currentTarget.clientHeight)); }}
          onKeyDown={e=>{ if(e.key==="ArrowDown"||e.key==="ArrowUp"){e.preventDefault();jump(viewport[0]+(e.key==="ArrowUp"?-1:1)*Math.max(1,viewport[1]-viewport[0]));} }}/>
        <div className="pointer-events-none absolute inset-x-0 min-h-1 border-y border-accent/50 bg-accent/15"
          style={{top:100*viewport[0]/rows+"%",height:100*Math.min(rows,viewport[1]-viewport[0]+1)/rows+"%"}}/>
      </>}
      {[
        ...git.slice(0,500).map(([line,end])=>({line,column:0,end,color:"bg-accent",label:t.git})),
        ...matches.map(line=>({line,column:0,end:line+1,color:"bg-warn",label:t.goTo})),
        ...info.diagnostics.map(d=>({line:d.line,column:d.column,end:d.line+1,color:"bg-danger",label:t.problem[d.problem] ?? d.problem})),
      ].map(({line,column,end,color,label},i) => <button key={i} tabIndex={-1} aria-label={label+" · "+(line+1)} data-tip={label+" · "+(line+1)}
        className={"absolute right-0 min-h-1 w-2 "+color} onClick={() => reveal(line,column)}
        style={{top:"min(calc(100% - 4px),"+100*visualRow(info.wraps,line,column)/rows+"%)",height:100*(end-line)/rows+"%"}}/>)}
    </div>
  </aside>;
}
