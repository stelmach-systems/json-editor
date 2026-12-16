import test from "node:test";
import assert from "node:assert/strict";
import { atPath } from "../src/schema.ts";

test("follow bundled pointers, nested tuples and recursive schemas", () => {
  const name = { type: "string", description: "Label" };
  const book = { properties: {
    title: { $ref: "#/files/1/a~1b~0" },
    parent: { $ref: "#" },
    coords: { prefixItems: [name], items: { type: "number" } }
  }, files: { "1": { "a/b~": name } } };
  assert.ok(atPath(book, ["parent","title"]).includes(name));
  assert.deepEqual(atPath(book, ["coords",0]), [name]);
  assert.equal(atPath(book, ["coords",1])[0].type, "number");
  assert.equal(atPath({$ref:"#"}, []).length, 1);
  assert.equal(atPath({$ref:"#/__proto__"}, []).length, 1);
});

import { EditorState } from "@codemirror/state";
import { assistance } from "../src/schema.ts";
import { strings } from "../src/i18n.ts";

function labels(marked, schema) {
  const pos = marked.indexOf("|");
  const state = EditorState.create({doc: marked.replace("|", ""), extensions: assistance(schema)});
  const complete = state.languageDataAt("autocomplete", pos)[0];
  return complete({state, pos, explicit:true})?.options.map(x => x.label) ?? [];
}

test("schema never inserts a rounded integer or a nested rounded default", () => {
  const schema = JSON.parse('{"properties":{"v":{"enum":[9007199254740993,42,"9007199254740993"],"default":{"n":9007199254740993}}}}');
  assert.deepEqual(labels('{"v":|}', schema), ["42",'"9007199254740993"']);
});

test("restricted boolean and nullable completions respect enum and const", () => {
  const values = v => labels('{"v":|}',{properties:{v}});
  assert.deepEqual(values({type:"boolean",enum:[true],default:false}),["true"]);
  assert.deepEqual(values({type:["boolean","null"], const:false}),["false"]);
  assert.deepEqual(values({type:["boolean","null"]}),["true","false","null"]);
});

test("key completions exclude siblings, including escaped and following names", () => {
  const node = {properties:{x:{},y:{},z:{}}};
  assert.deepEqual(labels('{"x":1, |}', node), ['"y"','"z"']);
  assert.deepEqual(labels('{"p":{"\\u0078":1, |, "y":2}}', {properties:{p:node}}), ['"z"']);
  assert.deepEqual(labels('{"x|":1}',node), ['"x"','"y"','"z"']);
});

test("the editor search labels follow the selected language", () => {
  const phrase = lang => EditorState.create({extensions: EditorState.phrases.of(strings[lang].editorPhrases ?? {})});
  assert.equal(phrase("pl").phrase("Find"), "Znajdź");
  assert.equal(phrase("pl").phrase("replace all"), "Zamień wszystko");
  assert.equal(phrase("en").phrase("Find"), "Find");
});
