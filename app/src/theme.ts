export type Theme = "system" | "light" | "dark";

const KEY = "theme";
const systemDark = window.matchMedia("(prefers-color-scheme: dark)");

export function loadTheme(): Theme {
  const saved = localStorage.getItem(KEY);
  return saved === "light" || saved === "dark" ? saved : "system";
}

export function applyTheme(theme: Theme): void {
  const dark = theme === "dark" || (theme === "system" && systemDark.matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  if (theme === "system") localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, theme);
}

/** Re-applies the theme when the system appearance changes. */
export function watchSystemTheme(current: () => Theme): () => void {
  const onChange = () => {
    if (current() === "system") applyTheme("system");
  };
  systemDark.addEventListener("change", onChange);
  return () => systemDark.removeEventListener("change", onChange);
}
