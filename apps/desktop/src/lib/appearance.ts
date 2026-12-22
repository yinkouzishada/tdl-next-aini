/**
 * 官方外观预设：明暗模式（深色 / 浅色 / 跟随系统）与强调色组合。
 * 状态保存在 localStorage，并通过 <html data-theme data-accent> 驱动 CSS 变量。
 */

export type ThemeMode = "dark" | "light" | "system";
export type ResolvedTheme = "dark" | "light";

export interface AccentDef {
  id: string;
  name: string;
  a: string;
  b: string;
}

export interface AppearancePreset {
  id: string;
  name: string;
  desc: string;
  mode: ResolvedTheme;
  accent: string;
}

export interface AppearanceState {
  mode: ThemeMode;
  accent: string;
}

export const ACCENTS: AccentDef[] = [
  { id: "aurora", name: "极光蓝橙", a: "#2aabee", b: "#e8622c" },
  { id: "ocean", name: "深海青蓝", a: "#22d3ee", b: "#3b82f6" },
  { id: "violet", name: "暮光紫粉", a: "#a78bfa", b: "#f472b6" },
  { id: "ember", name: "熔岩橙红", a: "#fb923c", b: "#ef4444" },
  { id: "forest", name: "森野绿青", a: "#34d399", b: "#06b6d4" },
  { id: "rose", name: "樱粉莓红", a: "#fb7185", b: "#c084fc" },
  { id: "gold", name: "鎏金琥珀", a: "#fbbf24", b: "#f97316" },
  { id: "slate", name: "石墨银灰", a: "#94a3b8", b: "#64748b" },
];

export const PRESETS: AppearancePreset[] = [
  { id: "aurora-night", name: "极光夜航", desc: "深色 · 蓝橙", mode: "dark", accent: "aurora" },
  { id: "mist-day", name: "晨雾白昼", desc: "浅色 · 蓝橙", mode: "light", accent: "aurora" },
  { id: "abyss-night", name: "深海夜潜", desc: "深色 · 青蓝", mode: "dark", accent: "ocean" },
  { id: "seasalt-day", name: "海盐晴空", desc: "浅色 · 青蓝", mode: "light", accent: "ocean" },
  { id: "dusk-night", name: "暮光紫霞", desc: "深色 · 紫粉", mode: "dark", accent: "violet" },
  { id: "sakura-day", name: "樱花奶霜", desc: "浅色 · 粉紫", mode: "light", accent: "rose" },
  { id: "lava-night", name: "熔岩暗夜", desc: "深色 · 橙红", mode: "dark", accent: "ember" },
  { id: "grove-day", name: "林间晨露", desc: "浅色 · 绿青", mode: "light", accent: "forest" },
];

const STORAGE_KEY = "tdln.appearance.v1";
const EVENT_NAME = "tdln:appearance";

function sanitize(raw: unknown): AppearanceState {
  const value = (raw ?? {}) as Partial<AppearanceState>;
  const mode: ThemeMode = value.mode === "light" || value.mode === "system" ? value.mode : "dark";
  const accent = ACCENTS.some((item) => item.id === value.accent) ? (value.accent as string) : "aurora";
  return { mode, accent };
}

export function loadAppearance(): AppearanceState {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (raw) return sanitize(JSON.parse(raw));
  } catch {
    /* 本地存储不可用时退回默认外观 */
  }
  return { mode: "dark", accent: "aurora" };
}

let current: AppearanceState = loadAppearance();

export function resolveTheme(mode: ThemeMode): ResolvedTheme {
  if (mode === "dark" || mode === "light") return mode;
  try {
    return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  } catch {
    return "dark";
  }
}

export function applyAppearance(state: AppearanceState = current): void {
  const root = document.documentElement;
  const theme = resolveTheme(state.mode);
  root.dataset.theme = theme;
  root.dataset.accent = state.accent;
  root.dataset.mode = state.mode;
  root.style.colorScheme = theme;
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta) meta.content = theme === "light" ? "#f4f6f9" : "#0e1014";
}

export function getAppearance(): AppearanceState {
  return current;
}

export function setAppearance(next: AppearanceState): AppearanceState {
  current = sanitize(next);
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(current));
  } catch {
    /* 忽略持久化失败，本次会话仍生效 */
  }
  applyAppearance();
  window.dispatchEvent(new CustomEvent<AppearanceState>(EVENT_NAME, { detail: current }));
  return current;
}

export function subscribeAppearance(listener: (state: AppearanceState) => void): () => void {
  const onCustom = (event: Event) => listener((event as CustomEvent<AppearanceState>).detail ?? current);
  window.addEventListener(EVENT_NAME, onCustom);
  return () => window.removeEventListener(EVENT_NAME, onCustom);
}

/** 在应用挂载前调用：先套用外观，再监听系统明暗变化（仅“跟随系统”模式生效）。 */
export function initAppearance(): void {
  applyAppearance();
  try {
    const media = window.matchMedia("(prefers-color-scheme: light)");
    const onChange = () => {
      if (current.mode === "system") applyAppearance();
    };
    if (typeof media.addEventListener === "function") media.addEventListener("change", onChange);
    else media.addListener(onChange);
  } catch {
    /* 环境不支持 matchMedia 时忽略 */
  }
}

export function findPreset(state: AppearanceState): AppearancePreset | undefined {
  return PRESETS.find((preset) => preset.mode === state.mode && preset.accent === state.accent);
}

export function accentById(id: string): AccentDef {
  return ACCENTS.find((accent) => accent.id === id) ?? ACCENTS[0];
}
