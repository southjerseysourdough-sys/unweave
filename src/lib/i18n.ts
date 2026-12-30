// Words, by key. To add a language, copy src/locales/en.json to its code, such as es.json,
// and translate the values. It's found by itself. Anything missing falls back to English.
import { useSettings } from "./settings.ts";

type Words = Record<string, string>;
const files = import.meta.glob<Words>("../locales/*.json", { eager: true, import: "default" });
const LOCALES = Object.fromEntries(
  Object.entries(files).map(([path, words]) => [path.replace(/^.*\/|\.json$/g, ""), words]),
);
const ENGLISH = LOCALES.en ?? {};

export const languages = Object.entries(LOCALES).map(([code, words]) => ({
  code,
  name: words.language ?? code,
}));

export function currentLanguage(): string {
  const chosen = useSettings.getState().language;
  if (chosen !== "auto" && LOCALES[chosen]) return chosen;
  for (const tag of navigator.languages) {
    const base = tag.split("-")[0] ?? "";
    if (LOCALES[tag]) return tag;
    if (LOCALES[base]) return base;
  }
  return "en";
}

type Values = Record<string, string | number>;

/** `t("list.songs", { count })` picks `list.songs.one` or `.other` as the language needs. */
export function t(key: string, values: Values = {}): string {
  const language = currentLanguage();
  const words = LOCALES[language] ?? ENGLISH;
  const find = (k: string) => words[k] ?? ENGLISH[k];
  let text = find(key);
  if (text === undefined && typeof values.count === "number") {
    text = find(`${key}.${new Intl.PluralRules(language).select(values.count)}`) ?? find(`${key}.other`);
  }
  return (text ?? key).replace(/\{(\w+)\}/g, (whole, name: string) => String(values[name] ?? whole));
}

/** The app's words for a failure, or the engine's own when there are none. */
export function failureText(failure: { code: string; message: string }): string {
  const text = t(`error.${failure.code}`);
  return text.startsWith("error.") ? failure.message : text;
}

/** Redraws a component when the language changes. */
export const useLanguage = () => useSettings((s) => s.language);
