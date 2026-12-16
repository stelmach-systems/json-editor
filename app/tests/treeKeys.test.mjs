import test from "node:test";
import assert from "node:assert/strict";
import { treeDestination as go } from "../src/treeKeys.ts";

test("tree keyboard navigation clamps pages and skips empty results", () => {
  assert.equal(go("End",0,0,20), null);
  assert.equal(go("End",0,70_000_000,20), 69_999_999);
  assert.equal(go("Home",97,100,20), 0);
  assert.equal(go("PageDown",15,100,20), 34);
  assert.equal(go("PageUp",2,100,20), 0);
  assert.equal(go("ArrowDown",99,100,20),99);
  assert.equal(go("ArrowUp",0,100,20),0);
  assert.equal(go("ArrowLeft",2,100,20),null);
});
