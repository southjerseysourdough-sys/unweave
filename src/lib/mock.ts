// A stand-in for the Rust side, so the interface runs in any browser: npm run dev:mock
//
// Add ?state= to the address to go straight to one: empty, model, downloading, reading, quick,
// working, done, failed or cancelled. There's no sound, but the playhead moves.
import type { Backend, DropEvent, ExportOptions, Music, News, Status, Stretch } from "./backend.ts";
import { LANES, SOURCES } from "./stems.ts";

const params = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
export const mockState = params.get("state") ?? "empty";
const PER_SECOND = 50;
const DURATION = 198;
const SIZE = 114_560_280;

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const fail = (code: string, extra = {}) => ({ code, message: code, ...extra });

/** A believable level for a stem at a moment, 0 to 1. */
function level(source: string, second: number): number {
  const n = SOURCES.indexOf(source as (typeof SOURCES)[number]);
  const noise = Math.abs(Math.sin(second * 91.7 * (n + 1)) * Math.cos(second * 37.3 + n));
  const phrase = Math.max(0, Math.sin(second / 7 + n * 1.7) + 0.55);
  const beat = (second * (104 / 60)) % 1;
  switch (source) {
    case "drums":
      return second < 6 ? 0 : (1 - beat) ** 2 * 0.85 + noise * 0.1;
    case "bass":
      return second < 12 ? 0 : 0.45 + 0.2 * Math.sin(second * 3) + noise * 0.1;
    case "vocals":
      return second < 18 || phrase < 0.35 ? 0.01 : phrase * 0.5 * (0.4 + noise);
    case "piano":
      return phrase * 0.35 * (1 - beat * 0.6);
    case "guitar":
      return 0.2 + 0.25 * phrase * noise;
    default:
      return 0.12 + 0.1 * noise;
  }
}

function stretch(start: number, end: number): Stretch {
  const from = Math.round(start * PER_SECOND);
  const to = Math.round(end * PER_SECOND);
  const lanes: Record<string, number[]> = {};
  for (const lane of [...LANES.six, ...LANES.four, ...LANES.two]) {
    lanes[lane.key] ??= Array.from({ length: to - from }, (_, i) => {
      const sum = lane.sources.reduce((all, source) => all + level(source, (from + i) / PER_SECOND) ** 2, 0);
      return Math.round(Math.min(1, Math.sqrt(sum)) * 255);
    });
  }
  return { from, lanes };
}

let installed = !["model", "downloading"].includes(mockState);
let have = mockState === "downloading" ? SIZE * 0.4 : 0;
const cancelled = new Set<string>();
const jumps = new Map<string, number>();
let tempo = 104;
const music = (): Music => ({
  bpm: tempo,
  steady: true,
  beats: Array.from({ length: Math.floor((DURATION * tempo) / 60) }, (_, i) => (i * 60) / tempo),
  key: { tonic: 9, minor: true },
});
const deck = { position: 0, at: 0, speed: 1, playing: false, loop: null as [number, number] | null };

function status(): Status {
  if (deck.playing) {
    deck.position += ((performance.now() - deck.at) / 1000) * deck.speed;
    if (deck.loop && deck.position >= deck.loop[1]) {
      deck.position = deck.loop[0] + ((deck.position - deck.loop[0]) % (deck.loop[1] - deck.loop[0]));
    }
    if (deck.position >= DURATION) Object.assign(deck, { position: DURATION, playing: false });
  }
  deck.at = performance.now();
  return { position: deck.position, duration: DURATION, playing: deck.playing, lost: false };
}

async function separate(id: string, at: number, tell: (news: News) => void) {
  cancelled.delete(id);
  const check = () => {
    if (cancelled.has(id)) throw fail("cancelled");
  };
  const freeze = async (state: string) => {
    if (mockState !== state) return;
    while (!cancelled.has(id)) await wait(100);
    check();
  };
  await wait(400);
  await freeze("reading");
  if (mockState === "failed") throw fail("corrupt");
  const whole = stretch(0, DURATION);
  const peaks = (whole.lanes.vocals ?? []).map((_, i) =>
    Math.round(Math.min(1, Math.hypot(...SOURCES.map((s) => level(s, i / PER_SECOND)))) * 255),
  );
  tell({ kind: "loaded", duration: DURATION, sampleRate: 44_100, channels: 2, peaksPerSecond: PER_SECOND, peaks });
  await wait(500);
  check();
  const fallback = params.has("fallback") ? "the graphics card failed on purpose" : null;
  tell({ kind: "device", device: fallback ? "cpu" : "direct-ml", fallback });
  jumps.set(id, at);
  const steps = 34;
  const quick = async () => {
    const place = jumps.get(id);
    if (place === undefined) return;
    jumps.delete(id);
    const start = Math.max(0, Math.min(place - 2, DURATION - 20));
    tell({ kind: "quickStarted", start, end: start + 20 });
    await wait(700);
    tell({ kind: "quick", start, end: start + 20, waves: stretch(start, start + 20) });
  };
  for (let i = 0; i < steps; i++) {
    await quick();
    await freeze("quick");
    if (i === 15) await freeze("working");
    if (i === 12 && mockState === "cancelled") throw fail("cancelled");
    check();
    await wait(mockState === "done" ? 15 : 260);
    const [from, until] = [(i / steps) * DURATION, ((i + 1) / steps) * DURATION];
    tell({ kind: "settled", until, fraction: (i + 1) / steps, waves: stretch(from, until) });
  }
  tell({ kind: "music", ...music() });
}

const saved: ExportOptions[] = [];

export const mock: Backend = {
  findSongs: async (paths) => ({
    songs: paths.map((path) => ({
      path,
      name: (path.split("/").at(-1) ?? path).replace(/\.\w+$/, ""),
      duration: DURATION,
    })),
    skipped: 0,
  }),
  takeOpenedPaths: async () =>
    ["empty", "model", "downloading"].includes(mockState)
      ? []
      : ["/music/Night Bus Home.wav", "/music/Paper Lanterns.mp3", "/music/Slow Tide (demo 3).flac"],
  musicFolder: async () => "/music/Unweave",
  modelStatus: async () => ({
    id: "htdemucs_6s",
    title: "Six stem model",
    author: "Simon Rouard, Francisco Massa and Alexandre Défossez, Meta AI (Hybrid Transformer Demucs)",
    source: "https://github.com/facebookresearch/demucs",
    conversion: "ONNX conversion by the Prisjam project, weights unchanged",
    license: "Unclear. The Demucs code is MIT, but its author has said the trained weights are not, and are for personal and research use.",
    licenseUrl: "https://github.com/facebookresearch/demucs/issues/327",
    weakest: "piano",
    file: { name: "htdemucs_6s.onnx", size: SIZE, sha256: "0".repeat(64), url: "https://huggingface.co/mock/htdemucs_6s.onnx" },
    installed,
    builtIn: params.has("builtin"),
    have,
    folder: "/models",
  }),
  downloadModel: async (onBytes) => {
    cancelled.delete("download");
    while (have < SIZE) {
      if (cancelled.has("download")) throw fail("cancelled");
      if (mockState !== "downloading") have = Math.min(SIZE, have + SIZE / 60);
      onBytes(have);
      await wait(60);
    }
    installed = true;
  },
  importModel: async () => {
    await wait(900);
    installed = true;
  },
  removeModel: async () => {
    installed = false;
    have = 0;
  },
  warmUp: async () => ({ device: "direct-ml", fallback: null }),
  setDevice: async () => {},
  separateSong: (id, _path, at, onNews) => separate(id, at, onNews),
  quickAt: async (id, seconds) => void jumps.set(id, seconds),
  retime: async (_id, faster) => {
    tempo *= faster ? 2 : 0.5;
    return music();
  },
  cancel: async (id) => void cancelled.add(id),
  forgetSong: async (id) => void cancelled.add(id),
  exportSong: async (_id, path, destination, options, reuse) => {
    if (params.has("clip") && options.format !== "wav32" && !options.allowClipping && options.gainDb === 0) {
      throw fail("would_clip", { clip: { stem: "Drums", overDb: 1.63 } });
    }
    if (!(reuse && saved.some((o) => JSON.stringify(o) === JSON.stringify(options)))) await wait(500);
    saved.push(options);
    const { range } = options;
    const name = (path.split("/").at(-1) ?? "").replace(/\.\w+$/, "") + (range ? " (loop)" : "");
    const all = options.layout === "karaoke" ? ["karaoke"] : LANES[options.layout].map((lane) => lane.id);
    const ids = options.mix ? ["mix"] : all.filter((id) => options.only.length === 0 || options.only.some((one) => one === id));
    const zip = options.zip && !options.mix ? `${destination}/${name}.zip` : null;
    const at = (id: string, ending: string) => ({ id, name: id, path: zip ?? `${destination}/${name}/${id}.${ending}` });
    return {
      folder: `${destination}/${name}`,
      files: options.midi === "only" ? [] : ids.map((id) => ({ ...at(id, "wav"), peak: 0.8 })),
      midi: options.midi === "no" ? [] : ids.map((id) => ({ ...at(id, "mid"), notes: 120 })),
      zip,
      sampleRate: 44_100,
      frames: Math.round((range ? range[1] - range[0] : DURATION) * 44_100),
      format: options.format,
    };
  },
  showInFolder: async () => {},
  deckLoad: async () => void Object.assign(deck, { position: 0, speed: 1, playing: false, loop: null }),
  deckPlay: async () => {
    status();
    if (deck.position >= DURATION) deck.position = 0;
    deck.playing = true;
  },
  deckPause: async () => {
    status();
    deck.playing = false;
  },
  deckSeek: async (seconds) => {
    status();
    deck.position = seconds;
  },
  deckLoop: async (range) => {
    status();
    deck.loop = range;
  },
  deckVarispeed: async (how) => {
    status();
    deck.speed = how.speed;
  },
  deckMix: async () => {},
  deckStatus: async () => status(),

  pickSongs: async () => ["/music/Night Bus Home.wav"],
  pickFolder: async () => "/music",
  pickModel: async () => "/downloads/htdemucs_6s.onnx",
  startDrag: async (_paths, _icon, onEnd) => onEnd(),
  onDrop: async (handler: (event: DropEvent) => void) => {
    const over = (event: DragEvent) => event.preventDefault();
    const enter = () => handler({ type: "enter" });
    const drop = (event: DragEvent) => {
      event.preventDefault();
      const paths = [...(event.dataTransfer?.files ?? [])].map((file) => `/dropped/${file.name}`);
      handler({ type: "drop", paths });
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragenter", enter);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragenter", enter);
      window.removeEventListener("drop", drop);
    };
  },
  onFilesOpened: async () => () => {},
  onClose: async () => () => {},
  quit: async () => {},
  dressWindow: async () => {},
  loadSettings: async () => ({
    saved: JSON.parse(localStorage.getItem("unweave-mock") ?? "null"),
    save: async (value) => localStorage.setItem("unweave-mock", JSON.stringify(value)),
  }),
};
