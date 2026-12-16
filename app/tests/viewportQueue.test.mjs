import test from "node:test";
import assert from "node:assert/strict";
import { viewportQueue } from "../src/viewportQueue.ts";

test("rapid scroll renders only the newest viewport and skips queued work", async () => {
  const request = viewportQueue();
  const calls = [];
  const visible = [];
  const pending = Promise.withResolvers();
  request(() => { calls.push(0); return pending.promise; }, value => visible.push(value), assert.fail);
  for (let i=1; i<=100; i++) {
    request(async () => { calls.push(i); return i; }, value => visible.push(value), assert.fail);
  }
  pending.resolve(0);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls, [0,100]);
  assert.deepEqual(visible, [100]);
});

test("hidden tab discards stale failures and pending requests", async () => {
  const request = viewportQueue();
  const pending = Promise.withResolvers();
  const seen = [];
  const report = value => seen.push(value);
  request(() => pending.promise, report, report);
  const cancel = request(async () => "hidden",report,report);
  cancel();
  pending.reject("stale revision");
  await new Promise(resolve => setImmediate(resolve));
  request(async () => "visible", report, report);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(seen, ["visible"]);
});
