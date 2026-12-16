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
