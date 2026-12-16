export function treeDestination(key: string, index: number, total: number, visible: number) {
  if (total <= 0) return null;
  const page = Math.max(1, visible - 1);
  switch (key) {
    case "ArrowUp": return Math.max(0, index - 1);
    case "ArrowDown": return Math.min(total - 1, index + 1);
    case "PageUp": return Math.max(0, index - page);
    case "PageDown": return Math.min(total - 1, index + page);
    case "Home": return 0;
    case "End": return total - 1;
    default: return null;
  }
}
