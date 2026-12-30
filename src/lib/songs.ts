// The list of songs and everything that happens to them. Its shape comes from Unreel's queue.
import { toast } from "sonner";
import { create } from "zustand";
import {
  backend,
  type ExportOptions,
  type Exported,
  type Failure,
  type ModelStatus,
  type Music,
  type News,
  type Running,
  toFailure,
} from "./backend.ts";
import { formatSize, lengthText } from "./display.ts";
import { failureText, t } from "./i18n.ts";
import * as player from "./player.ts";
import { exportOptions, saveFolder, useSettings } from "./settings.ts";
import { LANES, type StemId } from "./stems.ts";
import { merge, newWaves, type Waves } from "./waves.ts";

export type Phase = "waiting" | "reading" | "starting" | "working" | "done" | "failed" | "cancelled";

export type Song = {
  id: string;
  path: string;
  name: string;
  duration: number | null;
  sampleRate: number | null;
  channels: number | null;
  phase: Phase;
  /** Of the full song, 0 to 1. */
  progress: number;
  /** Seconds from the start that are separated for good. */
  until: number;
  /** The stretch Quick Listen covers. */
  quick: { start: number; end: number; ready: boolean } | null;
  /** Its tempo and key, once it's done. */
  music: Music | null;
  waves: Waves | null;
  /** Goes up whenever `waves` changes, because that's changed in place. */
  drawn: number;
  failure: Failure | null;
  saving: boolean;
  saved: Exported | null;
  /** Something to know about how it was saved. */
  note: string | null;
};

type State = {
  songs: Song[];
  selected: string | null;
  /** Null until it's been looked for. */
  model: ModelStatus | null;
  download: { have: number; failure: Failure | null; state: "idle" | "loading" | "importing" };
  running: Running | null;
  /** Stems left out when saving. Only until the app closes, so none go missing by surprise. */
  skipped: StemId[];
  /** A song that would clip, waiting for someone to choose. */
  clipping: { id: string; options: ExportOptions; clip: NonNullable<Failure["clip"]> } | null;
  /** Save only the loop. Someone has to choose it, for each save. */
  onlyLoop: boolean;
  /** A very short loop, waiting for someone to say that they meant it. */
  brief: { id: string; options: ExportOptions } | null;
};

export const useSongs = create<State>()(() => ({
  songs: [],
  selected: null,
  model: null,
  download: { have: 0, failure: null, state: "idle" },
  running: null,
  skipped: [],
  clipping: null,
  onlyLoop: false,
  brief: null,
}));

const get = useSongs.getState;
const set = useSongs.setState;
export const find = (id: string | null) => get().songs.find((song) => song.id === id);
export const selectedSong = () => find(get().selected);
export const useSelected = () => useSongs((s) => s.songs.find((song) => song.id === s.selected) ?? null);

function update(id: string, change: Partial<Song> | ((song: Song) => Partial<Song>)) {
  set((s) => ({
    songs: s.songs.map((song) =>
      song.id === id ? { ...song, ...(typeof change === "function" ? change(song) : change) } : song,
    ),
  }));
}

export const isRunning = (song: Song) => ["reading", "starting", "working"].includes(song.phase);
export const isBusy = (song: Song) => song.phase === "waiting" || isRunning(song);

/* The model */

export async function findModel() {
  try {
    const model = await backend.modelStatus();
    set((s) => ({ model, download: { ...s.download, have: model.have } }));
    if (model.installed) next();
  } catch (err) {
    toast.error(failureText(toFailure(err)));
  }
}

async function getModel(state: "loading" | "importing", work: () => Promise<void>) {
  set((s) => ({ download: { ...s.download, failure: null, state } }));
  let failure: Failure | null = null;
  try {
    await work();
  } catch (err) {
    failure = toFailure(err);
  }
  set((s) => ({ download: { ...s.download, state: "idle", failure: failure?.code === "cancelled" ? null : failure } }));
  await findModel();
  if (!failure && get().model?.installed) toast.success(t("model.installed"));
}

export const downloadModel = () =>
  getModel("loading", () =>
    backend.downloadModel((have) => set((s) => ({ download: { ...s.download, have } }))),
  );

export async function importModel() {
  const name = get().model?.file.name ?? "";
  const path = await backend.pickModel(t("model.importTitle", { name }));
  if (path) await getModel("importing", () => backend.importModel(path));
}

export async function removeModel() {
  try {
    await backend.removeModel();
    warmed = false;
    set({ running: null });
    toast.success(t("settings.modelRemoved"));
  } catch (err) {
    toast.error(failureText(toFailure(err)));
  }
  await findModel();
}

/* Adding */

let nextId = 1;

export async function addPaths(paths: string[]) {
  if (paths.length === 0) return;
  let found: Awaited<ReturnType<typeof backend.findSongs>>;
  try {
    found = await backend.findSongs(paths);
  } catch (err) {
    toast.error(failureText(toFailure(err)));
    return;
  }
  const known = new Set(get().songs.map((song) => song.path));
  const fresh = found.songs.filter((song) => !known.has(song.path));
  if (fresh.length === 0) {
    toast.info(found.songs.length > 0 ? t("add.known") : t("add.none"));
    return;
  }
  if (found.skipped > 0) toast.info(t("add.skipped", { count: found.skipped }));
  const added = fresh.map(
    ({ path, name, duration }): Song => ({
      id: String(nextId++),
      path,
      name,
      duration,
      sampleRate: null,
      channels: null,
      phase: "waiting",
      progress: 0,
      until: 0,
      quick: null,
      music: null,
      waves: null,
      drawn: 0,
      failure: null,
      saving: false,
      saved: null,
      note: null,
    }),
  );
  const [first] = added;
  // What was just added is what someone wants to see, unless another song is on its way.
  const busy = get().songs.some(isBusy);
  set((s) => ({ songs: [...s.songs, ...added] }));
  if (first && (!busy || !get().selected)) select(first.id);
  next();
}

let warmed = false;

/** Opens the model as soon as a song looks likely, so that Quick Listen comes sooner. */
export function warm() {
  if (warmed || get().running || !get().model?.installed) return;
  warmed = true;
  backend.warmUp().then(
    (running) => set({ running }),
    (err) => {
      warmed = false;
      console.warn("could not warm up", err);
    },
  );
}

/* Separating, one at a time */

/** Where Quick Listen begins. Many songs open with an intro, so a long one starts a bit in. */
export const opening = (duration: number | null) => (duration && duration > 60 ? Math.min(duration / 4, 60) : 0);

function next() {
  const { songs, model } = get();
  if (!model?.installed || songs.some(isRunning)) return;
  const song = songs.find((s) => s.id === get().selected && s.phase === "waiting") ?? songs.find((s) => s.phase === "waiting");
  if (song) void work(song.id).finally(next);
}

async function work(id: string) {
  const song = find(id);
  if (!song) return;
  const at = player.usePlayer.getState().song === id ? player.now() : opening(song.duration);
  update(id, {
    phase: "reading",
    progress: 0,
    until: 0,
    quick: null,
    music: null,
    waves: null,
    drawn: 0,
    failure: null,
    saved: null,
    note: null,
  });
  try {
    await backend.separateSong(id, song.path, at, (news) => hear(id, at, news));
  } catch (err) {
    const failure = toFailure(err);
    const cancelled = failure.code === "cancelled";
    update(id, { phase: cancelled ? "cancelled" : "failed", failure: cancelled ? null : failure, quick: null });
    if (player.usePlayer.getState().holding) player.setLoop(null);
    return;
  }
  if (!find(id)) return; // It was taken off the list.
  update(id, { phase: "done", progress: 1, until: find(id)?.duration ?? 0, quick: null });
  const { song: playing, holding } = player.usePlayer.getState();
  if (playing === id && holding) player.setLoop(null);
  if (useSettings.getState().autoSave) void save(id, { auto: true });
}

function hear(id: string, at: number, news: News) {
  switch (news.kind) {
    case "loaded": {
      const { duration, sampleRate, channels, peaks, peaksPerSecond } = news;
      update(id, { phase: "starting", duration, sampleRate, channels, waves: newWaves(peaks, peaksPerSecond) });
      if (get().selected === id) void player.open(id, duration, at);
      break;
    }
    case "device": {
      const known = get().running?.fallback === news.fallback;
      set({ running: { device: news.device, fallback: news.fallback } });
      update(id, { phase: "working" });
      if (news.fallback && !known) toast.warning(t("device.fell"));
      break;
    }
    case "quickStarted":
      update(id, { phase: "working", quick: { start: news.start, end: news.end, ready: false } });
      break;
    case "quick":
      update(id, (song) => {
        if (song.waves) merge(song.waves, news.waves, true);
        return { quick: { start: news.start, end: news.end, ready: true }, drawn: song.drawn + 1 };
      });
      playQuick(id, news.start, news.end);
      break;
    case "settled":
      update(id, (song) => {
        if (song.waves) merge(song.waves, news.waves, true);
        return { phase: "working", progress: news.fraction, until: news.until, drawn: song.drawn + 1 };
      });
      break;
    case "music":
      setMusic(id, news);
  }
}

function setMusic(id: string, { bpm, steady, beats, key }: Music) {
  update(id, { music: { bpm, steady, beats, key } });
  player.setBeats(id, beats);
}

/** Counts the beats twice or half as fast, for when Unweave counted differently than you do. */
export async function retime(id: string, faster: boolean) {
  const music = await backend.retime(id, faster);
  if (music) setMusic(id, music);
}

function playQuick(id: string, start: number, end: number) {
  const { song, playing, loop, holding } = player.usePlayer.getState();
  if (song !== id) return;
  // A loop someone made themself is left alone.
  if (!loop || holding) player.setLoop({ start, end, on: true }, true, true);
  if (!playing && (player.wasStopped() || !useSettings.getState().autoPlay)) return;
  const at = player.now();
  if (at < start || at >= end) void player.seek(start);
  if (!playing) void player.play();
}

/** Goes to a place. If its stems aren't ready, they're next. */
export function goTo(seconds: number) {
  void player.seek(seconds);
  const song = selectedSong();
  if (!song || !isRunning(song) || seconds < song.until) return;
  const { quick } = song;
  if (quick && seconds >= quick.start && seconds < quick.end) return;
  if (player.usePlayer.getState().holding) player.setLoop(null);
  void backend.quickAt(song.id, seconds);
}

/** Goes to a place and waits there, for a click on the stems. */
export function stopAt(seconds: number) {
  if (player.usePlayer.getState().playing) void player.pause();
  goTo(seconds);
}

export function cancelSong(id: string) {
  const song = find(id);
  if (song?.phase === "waiting") update(id, { phase: "cancelled" });
  else if (song && isRunning(song)) void backend.cancel(id);
}

export function retry(ids: string[]) {
  for (const id of ids) update(id, { phase: "waiting", failure: null });
  next();
}

/* Saving */

type SaveChoice = Partial<ExportOptions> & { auto?: boolean; sure?: boolean };

/** Loops shorter than this many seconds are only saved after asking. */
export const BRIEF = 2;

/** The loop that could be saved: one that someone made, and that's on. */
export const activeLoop = ({ loop, holding }: Pick<player.State, "loop" | "holding">) =>
  loop?.on && !holding ? loop : null;
player.usePlayer.subscribe((state) => {
  if (get().onlyLoop && !activeLoop(state)) set({ onlyLoop: false });
});

/** What part to save, as the engine wants it: nothing for the full song. */
function part(id: string): ExportOptions["range"] {
  const state = player.usePlayer.getState();
  const loop = get().onlyLoop && state.song === id ? activeLoop(state) : null;
  return loop && [loop.start, loop.end];
}

/** The stems ticked for saving, in order. */
export const chosen = (skipped = get().skipped) =>
  LANES[useSettings.getState().layout].map((lane) => lane.id).filter((id) => !skipped.includes(id));

export const choose = (id: StemId, on: boolean) =>
  set((s) => ({ skipped: on ? s.skipped.filter((other) => other !== id) : [...s.skipped, id] }));

/** What's ticked, as the engine wants it: nothing when that's everything. */
export const ticked = () => {
  const ids = chosen();
  return ids.length === LANES[useSettings.getState().layout].length ? [] : ids;
};

/** Nothing ticked isn't the same as everything. */
export function saveStems(id: string) {
  if (chosen().length > 0) void save(id, { only: ticked(), range: part(id) });
  else toast.info(t("save.none"));
}

/** Everything except the vocals, as one song. */
export const saveKaraoke = (id: string) =>
  void save(id, { layout: "karaoke", midi: "no", zip: false, range: part(id) });

/** What's heard now, as one song. */
export function saveMix(id: string) {
  const { how } = player.usePlayer.getState();
  const mix = { levels: player.levels(useSettings.getState().layout), how };
  void save(id, { mix, range: part(id) });
}

export async function save(id: string, { auto = false, sure = false, ...change }: SaveChoice = {}): Promise<Exported | null> {
  const song = find(id);
  if (song?.phase !== "done") {
    if (!auto) toast.info(t("save.notReady"));
    return null;
  }
  const options = exportOptions(change);
  if (options.range && !sure && options.range[1] - options.range[0] < BRIEF - 1e-6) {
    set({ brief: { id, options } });
    return null;
  }
  update(id, { saving: true });
  try {
    const saved = await exportIt(song, options);
    if (options.range) set({ onlyLoop: false });
    if (options.layout !== "karaoke" && !options.mix && !options.range) update(id, { saved });
    if (!auto) toast.success(savedText(saved, options), { action: { label: t("save.open"), onClick: () => void show(firstOf(saved)) } });
    return saved;
  } catch (err) {
    const failure = toFailure(err);
    if (failure.code === "cancelled") return null;
    if (failure.code === "would_clip" && failure.clip) {
      if (auto) {
        // Nobody asked for this save, so it keeps every level rather than asking or cutting.
        const saved = await save(id, { ...change, format: "wav32", auto: true });
        const note = t("save.asFloat", { stem: failure.clip.stem, format: t(`format.${options.format}`) });
        if (saved) update(id, { note });
        return saved;
      }
      set({ clipping: { id, options, clip: failure.clip } });
      return null;
    }
    toast.error(failureText(failure));
    return null;
  } finally {
    update(id, { saving: false });
  }
}

function savedText({ zip, files, midi, frames, sampleRate }: Exported, { mix, range }: ExportOptions) {
  const what = mix
    ? t("save.mixDone")
    : zip
      ? t("save.zipDone")
      : files.length > 0
        ? t("save.done", { count: files.length })
        : t("save.midiDone", { count: midi.length });
  return `${what} ${t(range ? "save.lengthLoop" : "save.lengthSong", { length: lengthText(frames / sampleRate) })}`;
}

/** Something to point at in the folder. */
export const firstOf = ({ zip, files, midi, folder }: Exported) => zip ?? (files[0] ?? midi[0])?.path ?? folder;

/** The same files again if nothing changed, so that dragging and saving don't make copies. */
const exportIt = (song: Song, options: ExportOptions) =>
  backend.exportSong(song.id, song.path, saveFolder(), options, true, () => {});

/** Files to drag, of one stem or of those that are ticked. They're made first if these settings
 * haven't been saved yet. A DAW can't open a zip, so it's never that. */
export async function filesToDrag(id: string, stem: StemId | null): Promise<string[] | null> {
  // The whole set is usually there already, from when the song was done.
  const only = ticked();
  const wanted = stem ? (id: string) => id === stem : (id: string) => only.length === 0 || only.includes(id as StemId);
  const saved = await save(id, { auto: true, zip: false });
  if (!saved) return null;
  return (saved.files.length > 0 ? saved.files : saved.midi).filter((file) => wanted(file.id)).map((file) => file.path);
}

export async function show(path: string) {
  try {
    await backend.showInFolder(path);
  } catch (err) {
    toast.error(failureText(toFailure(err)));
  }
}

/* Editing the list */

export function select(id: string) {
  const { selected } = get();
  if (selected === id) return;
  set({ selected: id });
  const song = find(id);
  if (song?.waves && song.duration) {
    void player.open(id, song.duration, opening(song.duration));
    // It may have finished while another song was open.
    if (song.music) player.setBeats(id, song.music.beats);
  } else player.close();
}

export function removeSongs(ids: string[]) {
  const { songs, selected } = get();
  const left = songs.filter((song) => !ids.includes(song.id));
  set({ songs: left });
  if (selected && ids.includes(selected)) {
    player.close();
    const at = songs.findIndex((song) => song.id === selected);
    const after = songs.slice(at).find((song) => !ids.includes(song.id)) ?? left.at(-1);
    set({ selected: null });
    if (after) select(after.id);
  }
  for (const id of ids) player.forget(id);
  for (const id of ids) void backend.forgetSong(id).catch(() => {});
}

export const clearFinished = () =>
  removeSongs(get().songs.filter((song) => song.phase === "done" && !song.saving).map((song) => song.id));

export const modelSize = (model: ModelStatus | null) => formatSize(model?.file.size ?? 0);
