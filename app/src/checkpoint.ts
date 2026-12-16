// Coalesce autosaves while a slower disk write is in flight. A close request
// must wait for the newest snapshot, even after an earlier write failed.
export function checkpointWriter(write: (data: string) => Promise<void>) {
  let pending: string | undefined;
  let running: Promise<boolean> | undefined;
  async function drain() {
    let saved = false;
    while (pending !== undefined) {
      const data = pending;
      pending = undefined;
      try {
        await write(data);
        saved = true;
      } catch {
        saved = false;
      }
    }
    running = undefined;
    return saved;
  }
  return (data: string) => {
    pending = data;
    running ??= Promise.resolve().then(drain);
    return running;
  };
}

export function checkpointDelay(elapsed: number) {
  return Math.max(0, Math.min(800, 5000 - elapsed));
}
