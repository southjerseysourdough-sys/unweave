import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { clean, DEFAULTS, THEMES } from "./settings.ts";

const css = readFileSync(new URL("../themes.css", import.meta.url), "utf8");
const words = JSON.parse(readFileSync(new URL("../locales/en.json", import.meta.url), "utf8"));

/** What a theme's block sets. */
const names = (theme: string) =>
  [...(css.split(`[data-theme="${theme}"] {`)[1]?.split("\n}")[0] ?? "").matchAll(/^  --([\w-]+):/gm)].map((m) => m[1]).sort();

/** The plain colors in a theme's block. */
function colors(theme: string): Record<string, string> {
  const block = css.split(`[data-theme="${theme}"] {`)[1]?.split("\n}")[0] ?? "";
  return Object.fromEntries([...block.matchAll(/--([\w-]+): (#[0-9a-f]{6});/g)].map((m) => [m[1], m[2]]));
}

function light(color: string): number {
  const [r = 0, g = 0, b = 0] = [1, 3, 5].map((at) => {
    const v = Number.parseInt(color.slice(at, at + 2), 16) / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [x, y] = [light(a), light(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const PANELS = ["background", "card", "popover", "muted", "track"];
const STEMS = ["vocals", "drums", "bass", "guitar", "piano", "other", "instrumental"];
/** What's drawn, what it's drawn on, and the least contrast: 4.5 to read it, 3 to see it. */
const PAIRS: [string[], string[], number][] = [
  [["foreground", "muted-foreground"], [...PANELS, "secondary"], 4.5],
  [["destructive", "warning"], ["background", "card", "popover"], 4.5],
  [["background"], ["foreground", "bright"], 4.5],
  [["input", "ring"], ["background", "card", "popover"], 3],
  [[...STEMS, "primary"], ["background", "card", "track"], 3],
];

for (const theme of THEMES) {
  test(`${theme} can be read`, () => {
    const all = colors(theme);
    assert.ok(all.background, "it has a block in themes.css");
    // One that's left out would come from the theme around it, which shows in the picker.
    assert.deepEqual(names(theme), names(DEFAULTS.theme));
    assert.ok(words[`theme.${theme}`], "it has a name");
    const weak = PAIRS.flatMap(([inks, papers, least]) =>
      inks.flatMap((ink) =>
        papers.flatMap((paper) => {
          const found = contrast(all[ink] ?? "", all[paper] ?? "");
          return found >= least ? [] : [`${ink} on ${paper} is ${found.toFixed(2)}, not ${least}`];
        }),
      ),
    );
    // The main button is a gradient, so its words are checked against each color in it.
    const metal = css.split(`[data-theme="${theme}"] {`)[1]?.split("--metal:")[1]?.split(";")[0] ?? "";
    for (const [color] of metal.matchAll(/#[0-9a-f]{6}/g)) {
      const found = contrast(all["primary-foreground"] ?? "", color);
      if (found < 4.5) weak.push(`the main button's words on ${color} are ${found.toFixed(2)}, not 4.5`);
    }
    assert.deepEqual(weak, []);
  });
}

test("an unknown theme falls back", () => {
  assert.equal(clean({ theme: "crust" }).theme, "crust");
  assert.equal(clean({ theme: "beige" }).theme, DEFAULTS.theme);
});
