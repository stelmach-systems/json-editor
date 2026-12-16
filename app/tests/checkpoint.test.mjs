import test from "node:test";
import assert from "node:assert/strict";
import { checkpointDelay, checkpointWriter } from "../src/checkpoint.ts";

test("continuous typing cannot postpone a checkpoint indefinitely", () => {
  assert.equal(checkpointDelay(0), 800);
  assert.equal(checkpointDelay(4800), 200);
  assert.equal(checkpointDelay(5300), 0);
});

test("close waits for the newest draft after an earlier write fails", async () => {
  const calls = [];
  let release;
  const writer = checkpointWriter(async data => {
    calls.push(data);
    if (data === "first") await new Promise((_, reject) => { release = reject; });
  });
  const first = writer("first");
  await Promise.resolve();
  writer("intermediate");
  const close = writer("last");
  assert.deepEqual(calls, ["first"]);
  release(new Error("disk full"));
  assert.equal(await close, true);
  assert.equal(await first, true);
  assert.deepEqual(calls, ["first", "last"]);
});

test("report final failure and permit a later retry", async () => {
  const writer = checkpointWriter(async data => { if (!data) throw new Error(); });
  assert.equal(await writer(""), false);
  assert.equal(await writer("retry"), true);
});
