import { getLocation } from "jsonc-parser";
import { EditorState } from "@codemirror/state";
import { hoverTooltip } from "@codemirror/view";
import type { Completion, CompletionContext } from "@codemirror/autocomplete";

export type Schema = {
  $ref?: string; title?: string; description?: string; enum?: unknown[]; default?: unknown; const?: unknown;
  type?: string; items?: Schema; properties?: Record<string, Schema>;
  allOf?: Schema[]; anyOf?: Schema[]; oneOf?: Schema[];
};
export function atPath(root: Schema, path: (string|number)[]) {
  function expand(nodes: Schema[]) {
    const seen = new Set<Schema>();
    function visit(s: Schema | undefined) {
      if (!s || typeof s !== "object" || seen.has(s)) return;
      seen.add(s);
      if (s.$ref?.startsWith("#/")) {
        let v: unknown = root;
        for (const k of s.$ref.slice(2).split("/")) v = (v as Record<string,unknown>)?.[k.replace(/~1/g,"/").replace(/~0/g,"~")];
        visit(v as Schema);
      }
      for (const group of [s.anyOf, s.oneOf, s.allOf]) if (Array.isArray(group)) group.forEach(visit);
    }
    nodes.forEach(visit);
    return Array.from(seen);
  }
  let nodes = expand([root]);
  for (const k of path) {
    nodes = expand(nodes.flatMap(s => (typeof k === "number" ? s.items : s.properties?.[k]) ?? []));
    if (!nodes.length) break;
  }
  return nodes;
}

export function assistance(schema: Schema) {
  function complete({state, pos, explicit}: CompletionContext) {
    if (state.doc.length > 1_000_000) return null;
    const raw = state.doc.toString();
    const loc = getLocation(raw,pos);
    const key = loc.isAtPropertyKey;
    const path = key ? loc.path.slice(0,-1) : loc.path;
    const prev = loc.previousNode;
    const from = prev && pos <= prev.offset + prev.length ? prev.offset : pos;
    const to = prev && prev.offset === from ? prev.offset + prev.length : pos;
    if (!explicit && from === pos && !/[:{,]\s*$/.test(raw.slice(Math.max(0,pos-10),pos))) return null;
    const options = new Map<string, Completion>();
    for (const node of atPath(schema,path)) {
      if (key) for (const [k,v] of Object.entries(node.properties ?? {})) {
        const label = JSON.stringify(k);
        const info = v.description || v.title;
        options.set(label,{ label, type:"property", info, detail:v.type, apply:label + (/^\s*:/.test(raw.slice(to,to+80)) ? "" : ": ") });
      } else {
        for (const value of [...(node.enum ?? []), node.const, node.default, ...(node.type === "boolean" ? [true,false] : [])]) {
          if (value === undefined) continue;
          const label = JSON.stringify(value);
          options.set(label, { label, type:"constant", info:node.description });
        }
      }
    }
    return options.size ? {from, to, options:Array.from(options.values())} : null;
  }
  return [EditorState.languageData.of(() => [{autocomplete: complete}]), hoverTooltip((view,pos) => {
    if (view.state.doc.length > 1_000_000) return null;
    const loc = getLocation(view.state.doc.toString(),pos);
    const n = loc.previousNode;
    if (!n || n.offset + n.length < pos) return null;
    const desc = atPath(schema,loc.path).map(s => s.description || s.title).find(Boolean);
    if (!desc) return null;
    return {pos:n.offset, end:n.offset+n.length, create:() => {
      const dom = document.createElement("div");
      dom.className = "max-w-sm bg-panel p-2 text-xs text-text";
      dom.textContent = desc;
      return {dom};
    }};
  })];
}
