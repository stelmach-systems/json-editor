import { parseTree, type Node } from "jsonc-parser";
import { parse as yaml } from "yaml";
import { parse as toml } from "smol-toml";
import Papa from "papaparse";

export type Format = "schemaGen" | "typescript" | "swift" | "yamlOut";
type Shape = { type?: string; properties?: Record<string, Shape>; required?: string[]; items?: Shape; anyOf?: Shape[] };

function infer(nodes: Node[]): Shape {
  const groups = new Map<string, Node[]>();
  for (const n of nodes) {
    const group = groups.get(n.type);
    if (group) group.push(n);
    else groups.set(n.type, [n]);
  }
  if (groups.size > 1) return { anyOf: Array.from(groups.values(), infer) };
  const type = nodes[0]?.type;
  if (type === "array") return { type, items: infer(nodes.flatMap(n => n.children ?? [])) };
  if (type !== "object") return { type };
  const fields = new Map<string, Node[]>();
  for (const obj of nodes) {
    const keys = new Set<string>();
    for (const prop of obj.children ?? []) {
      const [key, val] = prop.children!;
      if (keys.has(key.value)) throw Error("duplicateKeys");
      keys.add(key.value);
      const group = fields.get(key.value);
      if (group) group.push(val);
      else fields.set(key.value, [val]);
    }
  }
  return {
    type, properties: Object.fromEntries(Array.from(fields, ([k, v]) => [k, infer(v)])),
    required: Array.from(fields.keys()).filter(k => fields.get(k)!.length === nodes.length),
  };
}

function typescript(s: Shape, space = ""): string {
  if (s.anyOf) return s.anyOf.map(p => typescript(p, space)).join(" | ");
  if (s.items) return "Array<" + typescript(s.items, space) + ">";
  if (!s.properties) return s.type ?? "unknown";
  const required = new Set(s.required);
  return "{\n" + Object.entries(s.properties).map(([k, v]) =>
    space + "  " + JSON.stringify(k) + (required.has(k) ? ": " : "?: ") + typescript(v, space + "  ") + ";\n").join("") + space + "}";
}

function swift(root: Shape) {
  const declarations: string[] = [];
  let index = 0;
  function render(s: Shape, name: string): string {
    if (s.anyOf) {
      const nonNull = s.anyOf.filter(t => t.type !== "null");
      if (nonNull.length === 1) return render(nonNull[0], name) + "?";
      throw Error("swiftUnion");
    }
    if (s.items) return "[" + render(s.items, "Item" + ++index) + "]";
    if (!s.properties) return ({ number: "Double", string: "String", boolean: "Bool" } as Record<string,string>)[s.type ?? ""] ?? "String?";
    const required = new Set(s.required);
    const props = Object.entries(s.properties).map(([k, v], i) => {
      const type = render(v, "Model" + ++index);
      const variable = "field" + i + "_" + k.replace(/\W/g, "_");
      const key = '"' + Array.from(k, ch => /[\x00-\x1f"\\]/.test(ch)
        ? "\\u{" + ch.codePointAt(0)!.toString(16) + "}" : ch).join("") + '"';
      return { variable, key, type: type + (!required.has(k) && !type.endsWith("?") ? "?" : "") };
    });
    const keys = props.length ? "\n    enum CodingKeys: String, CodingKey {\n" + props.map(p => "        case " + p.variable + " = " + p.key).join("\n") + "\n    }\n" : "";
    declarations.push("struct " + name + ": Codable {\n" + props.map(p => "    let " + p.variable + ": " + p.type + "\n").join("") + keys + "}");
    return name;
  }
  const main = render(root, "Root");
  if (main !== "Root") declarations.push("typealias RootValue = " + main);
  return declarations.reverse().join("\n\n") + "\n";
}

// Block YAML with JSON-quoted strings. Keep the original number tokens verbatim.
function block(n: Node, raw: string, indent = ""): string {
  if (!n.children?.length) return raw.slice(n.offset, n.offset + n.length);
  return n.children.map(child => {
    const [key, value] = child.type === "property" ? child.children! : [null, child];
    const marker = key ? JSON.stringify(key.value) + ":" : "-";
    return indent + marker + (value.children?.length ? "\n" : " ") + block(value, raw, indent + "  ");
  }).join("\n");
}
export function generate(raw: string, kind: Format) {
  const root = parseTree(raw);
  if (!root) throw Error("invalidDocument");
  const shape = infer([root]);
  if (kind === "yamlOut") return block(root, raw) + "\n";
  if (kind === "swift") return swift(shape);
  if (kind === "typescript") return "export type Root = " + typescript(shape) + ";\n";
  return JSON.stringify({ $schema: "https://json-schema.org/draft/2020-12/schema", ...shape }, null, 2);
}

function encode(v: unknown): string {
  if (typeof v === "bigint") return v.toString();
  if (typeof v === "number" && !Number.isFinite(v)) throw Error("schemaNumber");
  if (v instanceof Date) return JSON.stringify(v);
  if (Array.isArray(v)) return "[" + v.map(encode).join(",") + "]";
  if (v && typeof v === "object") return "{" + Object.entries(v).map(([k,x]) => JSON.stringify(k) + ":" + encode(x)).join(",") + "}";
  return JSON.stringify(v);
}

function xmlTree(el: Element): unknown {
  return { name: el.tagName, attributes: Object.fromEntries(Array.from(el.attributes, a => [a.name, a.value])),
    children: Array.from(el.childNodes).flatMap<unknown>(n => n instanceof Element ? [xmlTree(n)] : [3,4].includes(n.nodeType) ? [n.nodeValue] : []) };
}

export function convert(raw: string, kind: "yaml" | "toml" | "xml" | "csv") {
  if (kind === "yaml") return encode(yaml(raw, { intAsBigInt: true, maxAliasCount: 0, stringKeys: true }));
  if (kind === "toml") return encode(toml(raw, { integersAsBigInt: "asNeeded", unsafeKeyBehaviour: "throw" }));
  if (kind === "xml") {
    if (/<!DOCTYPE/i.test(raw)) throw Error("invalidDocument");
    const xml = new DOMParser().parseFromString(raw, "application/xml");
    if (xml.querySelector("parsererror")) throw Error("invalidDocument");
    return encode(xmlTree(xml.documentElement));
  }
  // Papa's skipEmptyLines also drops a quoted empty single-column record.
  // Use record boundaries from the parser so multiline fields stay intact.
  const input = raw.replace(/^\uFEFF/, "");
  const rows: string[][] = [];
  let header: string[] | undefined;
  let start = 0;
  Papa.parse<string[]>(input, {
    step({data, errors, meta}) {
      if (errors.some(e => e.code !== "UndetectableDelimiter")) throw Error("invalidDocument");
      const blank = data.length === 1 && data[0] === "" && input[start] !== '"';
      start = meta.cursor;
      if (blank) return;
      if (!header) header = data;
      else if (data.length !== header.length) throw Error("invalidDocument");
      else rows.push(data);
    }
  });
  if (!header) throw Error("invalidDocument");
  if (new Set(header).size !== header.length) throw Error("duplicateKeys");
  const columns = header;
  return JSON.stringify(rows.map(r => Object.fromEntries(columns.map((k,i) => [k,r[i]]))));
}

// Parse a restricted GET command as data. No shell substitution, config or local files.
export function parseRequest(value: string) {
  const tokens: string[] = [];
  const input = value.trim().replace(/\\\r?\n/g, " ");
  const token = /\s*(?:"([^"]*)"|'([^']*)'|([^\s'"]+))(?=\s|$)/gy;
  while (token.lastIndex < input.length) {
    const m = token.exec(input);
    if (!m) throw Error("invalidUrl");
    tokens.push(m[1] ?? m[2] ?? m[3]);
  }
  const curl = tokens[0] === "curl";
  if (curl) tokens.shift();
  if (!curl && tokens.length !== 1) throw Error("invalidUrl");
  const headers: string[] = [];
  let address = "", follow = false;
  for (let i=0;i<tokens.length;i++) {
    const item=tokens[i];
    if (curl && (item === "-X" || item === "--request")) {
      if (tokens[++i]?.toUpperCase() !== "GET") throw Error("invalidUrl");
    } else if (curl && (item === "-L" || item === "--location")) follow=true;
    else if (curl && (item === "-H" || item === "--header")) {
      const header=tokens[++i] ?? "";
      if (!/^[\w-]+:[^\r\n]*$/.test(header)) throw Error("invalidUrl");
      headers.push(header);
    } else {
      const url=curl && item==="--url" ? tokens[++i] : item;
      if (address || !url || !/^https?:\/\/\S+$/i.test(url)) throw Error("invalidUrl");
      address=url;
    }
  }
  if (!address) throw Error("invalidUrl");
  const url = new URL(address);
  if (url.username || url.password || (headers.length && (url.protocol!=="https:" || follow))) throw Error("invalidUrl");
  return {url:url.href,headers,follow};
}
export function getUrl(value:string) { return parseRequest(value).url; }
