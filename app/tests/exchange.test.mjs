import { test } from "node:test";
import assert from "node:assert/strict";
import { convert, generate, getUrl, parseRequest } from "../src/convert.ts";
import { position, visualRow, rowCount } from "../src/rows.ts";
import { atPath } from "../src/schema.ts";

test("JSON to YAML retains decimal tokens and big integers", () => {
  const raw = '{"id":1234567890123456789012345,"price":2.370,"list":["false",[],{},true]}';
  const yaml = generate(raw,"yamlOut");
  assert.match(yaml,/2\.370/);
  assert.equal(convert(yaml,"yaml"),raw.replace("2.370","2.37"));
});

test("CSV preserves data, rejects conflicting keys and uneven rows", () => {
  assert.equal(convert('id,label\r\n0123,"A,B"\r\n',"csv"),'[{"id":"0123","label":"A,B"}]');
  assert.throws(() => convert("id,id\n1,2","csv"),/duplicateKeys/);
  assert.throws(() => convert("id,x\n1,2,3","csv"),/invalidDocument/);
});

test("TOML and YAML use exact integer input", () => {
  assert.equal(convert("a = 9223372036854775807","toml"),'{"a":9223372036854775807}');
  assert.throws(() => convert("a: &a [1]\nb: *a","yaml"));
  assert.throws(() => convert("x: .inf","yaml"),/schemaNumber/);
});

test("schema, Swift and TypeScript distinguish optional fields", () => {
  const data = '[{"x":true,"a":"abc"},{"x":false}]';
  const schema = JSON.parse(generate(data,"schemaGen"));
  assert.deepEqual(schema.items.required,["x"]);
  assert.match(generate(data,"typescript"),/"a"\?: string/);
  assert.match(generate(data,"swift"),/_a: String\?/);
  assert.throws(() => generate('{"x":true,"x":null}',"schemaGen"),/duplicateKeys/);
});

test("internal pointers resolve through array items and cyclic references", () => {
  const schema = {properties:{x:{type:"array",items:{$ref:"#/definitions/a~1b"}}},definitions:{"a/b":{properties:{field:{enum:[1,2]}},allOf:[{$ref:"#/definitions/a~1b"}]}}};
  assert.deepEqual(atPath(schema,["x",0,"field"])[0].enum,[1,2]);
});

test("curl import takes a single explicit URL", () => {
  assert.equal(getUrl('curl -X GET "https://example.com/data?q=1&n=2"'),"https://example.com/data?q=1&n=2");
  for (const value of ["file:///tmp/x","curl https://example.com -d x","curl -X POST https://example.org","https://u:p@example.org"]) assert.throws(() => getUrl(value));
});

test("custom headers stay on the original HTTPS endpoint", () => {
  assert.deepEqual(parseRequest("curl -H 'Accept: application/json' https://example.com/data"),
    {url:"https://example.com/data",headers:["Accept: application/json"],follow:false});
  assert.equal(parseRequest("curl -L https://example.org").follow,true);
  for(const s of ["curl -L -H 'X-Key: x' https://example.org","curl -H @file https://example.org","curl -H 'X-Key: x' http://example.org"]) assert.throws(()=>parseRequest(s));
});

test("virtual row indexes round-trip across adjacent long lines and a short tail", () => {
  const wraps = [[0, 100000], [1, 100050], [4, 100080]];
  assert.equal(rowCount(6, wraps), 100086);
  for (const row of [0,1,99999,100000,100001,100051,100052,100054,100084,100085]) {
    const {line,column} = position(wraps,row);
    assert.equal(visualRow(wraps,line,column), row);
  }
  assert.deepEqual(position(wraps,100051), {line:1,column:8000});
  assert.equal(visualRow(wraps,0,159),0);
  assert.equal(visualRow(wraps,0,160),1);
  assert.equal(visualRow(wraps,1,99999),100051);
  assert.deepEqual(position([],11), {line:11,column:0});
});

test("CSV preserves quoted empty records while skipping physical blanks", () => {
  for (const eol of ["\n","\r\n","\r"]) {
    const raw = ["name",'""',"","abc",'""'].join(eol);
    assert.deepEqual(JSON.parse(convert("\ufeff"+raw,"csv")),[{name:""},{name:"abc"},{name:""}]);
  }
  assert.deepEqual(JSON.parse(convert('name\n"a\n\nb"\n""\n',"csv")),[{name:"a\n\nb"},{name:""}]);
});
