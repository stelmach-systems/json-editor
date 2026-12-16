// At most one IPC call in flight and one waiting. Discard intermediate scroll
// positions, stale filters and responses delivered after a tab is hidden.
export function viewportQueue<T>() {
  type Job = { read: () => Promise<T>; show: (value: T) => void; fail: (error: unknown) => void };
  let active: Job | undefined;
  let latest: Job | undefined;

  async function run(job: Job) {
    active = job;
    try {
      const result = await job.read();
      if (latest === job) job.show(result);
    } catch (error) {
      if (latest === job) job.fail(error);
    } finally {
      active = undefined;
      if (latest === job) latest = undefined;
      if (latest) void run(latest);
    }
  }

  return (read: Job["read"], show: Job["show"], fail: Job["fail"]) => {
    const job = { read, show, fail };
    latest = job;
    if (!active) void run(job);
    return () => { if (latest === job) latest = undefined; };
  };
}
