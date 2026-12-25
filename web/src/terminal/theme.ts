import type { ITheme } from "@xterm/xterm";

/** Colours for the terminal itself. Must match --term-bg and --term-fg in tokens.css. */
const DARK: ITheme = {
  background: "#141414",
  foreground: "#F2F2F0",
  cursor: "#F2F2F0",
  cursorAccent: "#141414",
  selectionBackground: "#3D5AFE66",
  // The rest are xterm's own; its grey and blue are too dim on black.
  brightBlack: "#8A8A86",
  brightBlue: "#8C9EFF",
};

/** On paper a program's own colours are darker, so each is readable (tested at 4.5:1). */
const LIGHT: ITheme = {
  background: "#ECEAE3",
  foreground: "#0A0A0A",
  cursor: "#0A0A0A",
  cursorAccent: "#ECEAE3",
  selectionBackground: "#2A44E040",
  black: "#0A0A0A",
  red: "#B01E0E",
  green: "#1D6432",
  yellow: "#6F5100",
  blue: "#2A44E0",
  magenta: "#94205C",
  cyan: "#0A5C73",
  white: "#4A4A46",
  brightBlack: "#5E5E5A",
  brightRed: "#B01E0E",
  brightGreen: "#1D6432",
  brightYellow: "#6F5100",
  brightBlue: "#2A44E0",
  brightMagenta: "#94205C",
  brightCyan: "#0A5C73",
  brightWhite: "#0A0A0A",
};

/**
 * What xterm draws with in one theme. Programs that pick exact colours for a
 * dark screen stay readable on paper: xterm darkens text below 4.5:1 there.
 */
export function terminalColours(theme: "dark" | "light"): { theme: ITheme; minimumContrastRatio: number } {
  return theme === "light" ? { theme: LIGHT, minimumContrastRatio: 4.5 } : { theme: DARK, minimumContrastRatio: 1 };
}
