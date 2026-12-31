// The themes, and putting one on the window. Their colors are in src/themes.css.
import { backend } from "./backend.ts";
import { type Theme, useSettings } from "./settings.ts";

const LIGHT: Theme[] = ["studio", "crust"];

function wear(theme: Theme) {
  const root = document.documentElement;
  const dark = !LIGHT.includes(theme);
  root.dataset.theme = theme;
  // shadcn/ui's `dark:` styles look for this.
  root.classList.toggle("dark", dark);
  // The title bar, and what shows behind the page while the window is resized.
  const background = getComputedStyle(root).getPropertyValue("--background").trim();
  backend.dressWindow(dark, background).catch((err) => console.error("could not color the window", err));
}

/** Call once, before anything is drawn. It hears of a change before React does, so whatever
 * draws on a canvas finds the new colors already there. */
export function followTheme() {
  wear(useSettings.getState().theme);
  useSettings.subscribe((now, before) => {
    if (now.theme !== before.theme) wear(now.theme);
  });
}
