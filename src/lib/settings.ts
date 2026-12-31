// Choices kept between launches. The shape comes from Unreel.
import { create } from "zustand";
import { backend, type DeviceChoice, type ExportOptions, type Format, type Midi } from "./backend.ts";
import type { Layout } from "./stems.ts";

export const THEMES = ["oxblood", "steel", "midnight", "phosphor", "studio", "crust"] as const;
export type Theme = (typeof THEMES)[number];

export type Settings = {
  theme: Theme;
  layout: Layout;
  format: Format;
  exactSum: boolean;
  midi: Midi;
  zip: boolean;
  device: DeviceChoice;
  autoSave: boolean;
  autoPlay: boolean;
  /** Null means the Unweave folder in Music. */
  folder: string | null;
  language: string;
  /** For listening in the app, 0 to 100. It never changes the saved files. */
  volume: number;
};

export const DEFAULTS: Settings = {
  theme: "oxblood",
  layout: "six",
  format: "wav24",
  exactSum: false,
  midi: "no",
  zip: false,
  device: "auto",
  autoSave: true,
  autoPlay: true,
  folder: null,
  language: "auto",
  volume: 90,
};

/** Keeps only values this version understands, in case the file is old or was edited. */
export function clean(from: unknown): Settings {
  const saved = (typeof from === "object" && from !== null ? from : {}) as Record<string, unknown>;
  const pick = <K extends keyof Settings>(key: K, ok: (v: unknown) => boolean): Settings[K] =>
    ok(saved[key]) ? (saved[key] as Settings[K]) : DEFAULTS[key];
  const oneOf =
    (...options: unknown[]) =>
    (v: unknown) =>
      options.includes(v);
  const flag = (v: unknown) => typeof v === "boolean";
  const text = (v: unknown) => typeof v === "string" && v !== "";
  return {
    theme: pick("theme", oneOf(...THEMES)),
    layout: pick("layout", oneOf("two", "four", "six")),
    format: pick("format", oneOf("wav16", "wav24", "wav32", "flac")),
    exactSum: pick("exactSum", flag),
    midi: pick("midi", oneOf("no", "also", "only")),
    zip: pick("zip", flag),
    device: pick("device", oneOf("auto", "gpu", "cpu")),
    autoSave: pick("autoSave", flag),
    autoPlay: pick("autoPlay", flag),
    folder: pick("folder", text),
    language: pick("language", text),
    volume: pick("volume", (v) => Number.isInteger(v) && Number(v) >= 0 && Number(v) <= 100),
  };
}

type State = Settings & {
  /** The folder used when none was picked. */
  music: string;
  change: (part: Partial<Settings>) => void;
};

let save: ((value: unknown) => Promise<void>) | null = null;

export const useSettings = create<State>()((set, get) => ({
  ...DEFAULTS,
  music: "",
  change: (part) => {
    set(part);
    const { change: _, music: __, ...settings } = get();
    save?.(settings).catch((err) => console.error("could not save settings", err));
    if (part.device) void backend.setDevice(part.device);
  },
}));

export async function loadSettings() {
  try {
    const store = await backend.loadSettings();
    save = store.save;
    useSettings.setState({ ...clean(store.saved), music: await backend.musicFolder() });
    await backend.setDevice(useSettings.getState().device);
  } catch (err) {
    console.error("could not load settings", err);
  }
}

export const saveFolder = () => useSettings.getState().folder ?? useSettings.getState().music;

export function exportOptions(change: Partial<ExportOptions> = {}): ExportOptions {
  const { layout, format, exactSum, midi, zip } = useSettings.getState();
  const plain = { only: [], range: null, mix: null, gainDb: 0, allowClipping: false };
  return { layout, format, exactSum, midi, zip, ...plain, ...change };
}
