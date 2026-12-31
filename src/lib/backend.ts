// Typed calls to the Rust side. Shapes match src-tauri/src/commands.rs.
import { startDrag } from "@crabnebula/tauri-plugin-drag";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { load } from "@tauri-apps/plugin-store";
import { mock } from "./mock.ts";
import type { Layout, Source, StemId } from "./stems.ts";

export type Device = "direct-ml" | "core-ml" | "cpu";
export type DeviceChoice = "auto" | "gpu" | "cpu";
export type Format = "wav16" | "wav24" | "wav32" | "flac";
export type Running = { device: Device; fallback: string | null };
/** Peaks 0 to 255 from peak number `from`, by lane. */
export type Stretch = { from: number; lanes: Record<string, number[]> };

export type News =
  | {
      kind: "loaded";
      duration: number;
      sampleRate: number;
      channels: number;
      peaksPerSecond: number;
      peaks: number[];
    }
  | ({ kind: "device" } & Running)
  | { kind: "quickStarted"; start: number; end: number }
  | { kind: "quick"; start: number; end: number; waves: Stretch }
  | { kind: "settled"; until: number; fraction: number; waves: Stretch }
  | ({ kind: "music" } & Music);

/** What Unweave heard in the stems. Anything it wasn't sure of is null. */
export type Music = {
  bpm: number | null;
  /** One tempo fits the whole song. */
  steady: boolean;
  /** In seconds. */
  beats: number[];
  key: Key | null;
};
/** 0 is C and 11 is B. */
export type Key = { tonic: number; minor: boolean };
/** 1 is the song's own speed, and 0 its own key. */
export type Varispeed = { speed: number; semitones: number };

export type Midi = "no" | "also" | "only";
export type FoundSong = { path: string; name: string; duration: number | null };
export type ExportOptions = {
  layout: Layout | "karaoke";
  /** Empty for all of them. */
  only: StemId[];
  format: Format;
  exactSum: boolean;
  midi: Midi;
  zip: boolean;
  range: [number, number] | null;
  /** One file of the stems mixed like this, instead of the stems. */
  mix: { levels: [Source, number][]; how: Varispeed } | null;
  gainDb: number;
  allowClipping: boolean;
};
export type Exported = {
  folder: string;
  files: { id: string; name: string; path: string; peak: number }[];
  midi: { id: string; name: string; path: string; notes: number }[];
  zip: string | null;
  sampleRate: number;
  frames: number;
  format: Format;
};
export type ModelStatus = {
  id: string;
  title: string;
  author: string;
  source: string;
  conversion: string;
  license: string;
  licenseUrl: string;
  weakest: string | null;
  file: { name: string; size: number; sha256: string; url: string };
  installed: boolean;
  /** It came with the app, so there's nothing to download or remove. */
  builtIn: boolean;
  have: number;
  folder: string;
};
export type Status = { position: number; duration: number; playing: boolean; lost: boolean };
export type Mix = {
  volume: number;
  original: boolean;
  stems: Record<Source, { gain: number; audible: boolean }>;
};
export type Failure = {
  code: string;
  message: string;
  clip?: { stem: string; overDb: number };
};

export function toFailure(err: unknown): Failure {
  if (typeof err === "object" && err !== null && "code" in err && "message" in err) return err as Failure;
  console.error(err);
  return { code: "internal", message: "Something unexpected went wrong. Please try again." };
}

function channel<T>(onMessage: (message: T) => void) {
  const c = new Channel<T>();
  c.onmessage = onMessage;
  return c;
}

export type DropEvent = { type: "enter" | "leave" } | { type: "drop"; paths: string[] };
export const SONG_EXTENSIONS = ["mp3", "wav", "wave", "flac", "m4a", "aac", "ogg", "oga"];

const native = {
  findSongs: (paths: string[]) => invoke<{ songs: FoundSong[]; skipped: number }>("find_songs", { paths }),
  takeOpenedPaths: () => invoke<string[]>("take_opened_paths"),
  musicFolder: () => invoke<string>("music_folder"),
  modelStatus: () => invoke<ModelStatus>("model_status"),
  downloadModel: (onBytes: (bytes: number) => void) =>
    invoke<void>("download_model", { onBytes: channel(onBytes) }),
  importModel: (path: string) => invoke<void>("import_model", { path }),
  removeModel: () => invoke<void>("remove_model"),
  warmUp: () => invoke<Running>("warm_up"),
  setDevice: (choice: DeviceChoice) => invoke<void>("set_device", { choice }),
  separateSong: (id: string, path: string, at: number, onNews: (news: News) => void) =>
    invoke<void>("separate_song", { id, path, at, onNews: channel(onNews) }),
  quickAt: (id: string, seconds: number) => invoke<void>("quick_at", { id, seconds }),
  retime: (id: string, faster: boolean) => invoke<Music | null>("retime", { id, faster }),
  cancel: (id: string) => invoke<void>("cancel", { id }),
  forgetSong: (id: string) => invoke<void>("forget_song", { id }),
  exportSong: (
    id: string,
    path: string,
    destination: string,
    options: ExportOptions,
    reuse: boolean,
    onFraction: (fraction: number) => void,
  ) =>
    invoke<Exported>("export_song", { id, path, destination, options, reuse, onFraction: channel(onFraction) }),
  showInFolder: (path: string) => invoke<void>("show_in_folder", { path }),
  deckLoad: (id: string) => invoke<void>("deck_load", { id }),
  deckPlay: () => invoke<void>("deck_play"),
  deckPause: () => invoke<void>("deck_pause"),
  deckSeek: (seconds: number) => invoke<void>("deck_seek", { seconds }),
  deckLoop: (range: [number, number] | null) => invoke<void>("deck_loop", { range }),
  deckVarispeed: (how: Varispeed) => invoke<void>("deck_varispeed", { how }),
  deckMix: (mix: Mix) => invoke<void>("deck_mix", { mix }),
  deckStatus: () => invoke<Status>("deck_status"),

  pickSongs: async (title: string, filter: string) =>
    (await open({ title, multiple: true, filters: [{ name: filter, extensions: SONG_EXTENSIONS }] })) ?? [],
  pickFolder: (title: string, defaultPath?: string) => open({ title, directory: true, defaultPath }),
  pickModel: (title: string) => open({ title, filters: [{ name: "ONNX", extensions: ["onnx"] }] }),
  startDrag: (paths: string[], icon: string, onEnd: () => void) =>
    startDrag({ item: paths, icon, mode: "copy" }, onEnd),
  onDrop: (handler: (event: DropEvent) => void) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "drop") handler({ type: "drop", paths: payload.paths });
      else if (payload.type !== "over") handler({ type: payload.type });
    }),
  onFilesOpened: (handler: (paths: string[]) => void) =>
    listen<string[]>("files-opened", (event) => handler(event.payload)),
  onClose: (handler: (stay: () => void) => void) =>
    getCurrentWindow().onCloseRequested((event) => handler(() => event.preventDefault())),
  quit: () => getCurrentWindow().destroy(),
  dressWindow: async (dark: boolean, background: string) => {
    await getCurrentWindow().setTheme(dark ? "dark" : "light");
    await getCurrentWindow().setBackgroundColor(background as `#${string}`);
  },
  loadSettings: async (): Promise<{ saved: unknown; save: (value: unknown) => Promise<void> }> => {
    const store = await load("settings.json", { autoSave: 200, defaults: {} });
    return { saved: await store.get("settings"), save: (value) => store.set("settings", value) };
  },
};

export type Backend = typeof native;
/** `npm run dev:mock` runs the whole interface in a browser, with no model and no Rust. */
export const MOCK = import.meta.env?.MODE === "mock";
export const backend: Backend = MOCK ? mock : native;
