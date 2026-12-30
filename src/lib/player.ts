// What's playing, and how the stems are mixed.
//
// The Rust player is the only clock. Its position is asked for eight times a second, and the
// playhead glides between answers. That part comes from Prisjam's useTransport.ts (MIT OR
// Apache-2.0), commit 997636c, as a store here instead of a hook, without count-in.
import { create } from "zustand";
import { backend, type Mix, type Status, toFailure, type Varispeed } from "./backend.ts";
import { bars, FASTEST, PLAIN, SLOWEST, snap, snapRange } from "./music.ts";
import { useSettings } from "./settings.ts";
import { LANES, type Lane, type Layout, type Source, SOURCES, type StemId } from "./stems.ts";

export type Control = { gain: number; mute: boolean; solo: boolean };
export type Loop = { start: number; end: number; on: boolean };
const FLAT: Control = { gain: 1, mute: false, solo: false };

export type State = {
  song: string | null;
  duration: number;
  playing: boolean;
  /** Hear the original instead of the stems. */
  original: boolean;
  controls: Partial<Record<StemId, Control>>;
  loop: Loop | null;
  how: Varispeed;
  /** Where the song's beats are, for loops to start and end on. */
  beats: number[];
  /** The loop is only there to hold Quick Listen until the rest is ready. */
  holding: boolean;
  /** There's nothing to play through. */
  silent: string | null;
};

export const usePlayer = create<State>()(() => ({
  song: null,
  duration: 0,
  playing: false,
  original: false,
  controls: {},
  loop: null,
  how: PLAIN,
  beats: [],
  holding: false,
  silent: null,
}));
const get = usePlayer.getState;
const set = usePlayer.setState;

/** How each song was left, for when it's picked again. Its loop isn't kept, because one that
 * came back unasked could be saved by mistake. */
type Memory = Pick<State, "original" | "controls" | "how" | "beats"> & { at: number };
const memories = new Map<string, Memory>();

function remember() {
  const { song, original, controls, how, beats } = get();
  if (song) memories.set(song, { original, controls, how, beats, at: now() });
}

export const forget = (song: string) => void memories.delete(song);

/* The clock */

type Listener = (seconds: number) => void;
const listeners = new Set<Listener>();
const base = { position: 0, at: 0 };
let ticking = 0;
let polling: ReturnType<typeof setInterval> | null = null;
/** Answers to questions asked before a seek would put the playhead back. */
let asked = 0;

const emit = (seconds: number) => {
  for (const listener of listeners) listener(seconds);
};

export function onPosition(listener: Listener) {
  listeners.add(listener);
  listener(now());
  return () => void listeners.delete(listener);
}

/** Where the playhead is at this instant. */
export function now(): number {
  const { playing, duration, loop, how } = get();
  if (!playing) return base.position;
  const guess = Math.min(duration, base.position + ((performance.now() - base.at) / 1000) * how.speed);
  return loop?.on && base.position <= loop.end ? Math.min(guess, loop.end) : guess;
}

function hold(position: number) {
  base.position = position;
  base.at = performance.now();
}

function tick() {
  emit(now());
  ticking = get().playing ? requestAnimationFrame(tick) : 0;
}

async function poll() {
  const question = ++asked;
  let status: Status;
  try {
    status = await backend.deckStatus();
  } catch {
    return;
  }
  if (question !== asked || get().song === null) return;
  if (status.lost) {
    // Headphones were unplugged, or the output changed. Load the song again on the new one.
    const { song } = get();
    const at = now();
    setPlaying(false);
    if (song) void open(song, get().duration, at);
    return;
  }
  hold(status.position);
  setPlaying(status.playing);
  if (!status.playing) emit(status.position);
}

function setPlaying(playing: boolean) {
  if (get().playing !== playing) {
    if (!playing) base.position = now();
    base.at = performance.now();
    set({ playing });
  }
  if (playing && !ticking) ticking = requestAnimationFrame(tick);
  if (playing && !polling) polling = setInterval(() => void poll(), 125);
  if (!playing && polling) {
    clearInterval(polling);
    polling = null;
  }
}

/* Playing */

let opening = 0;
/** Someone stopped it themself, so nothing else may start it again. */
let stopped = false;
export const wasStopped = () => stopped;

/** Loads a song that has been read. Stems join in as they're found. A song that was open before
 * comes back the way it was left. */
export async function open(song: string, duration: number, from = 0) {
  const turn = ++opening;
  asked++;
  stopped = false;
  const same = get().song === song;
  if (!same) remember();
  setPlaying(false);
  const { at, ...left } = (!same && memories.get(song)) || { at: from };
  hold(at);
  const fresh = { original: false, controls: {}, loop: null, how: PLAIN, beats: [], holding: false };
  set(same ? { duration } : { ...fresh, song, duration, ...left });
  emit(at);
  sendMix();
  try {
    await backend.deckLoad(song);
    if (turn !== opening) return;
    set({ silent: null });
    sendMix();
    const { loop, how } = get();
    await backend.deckVarispeed(how);
    await backend.deckLoop(loop?.on ? [loop.start, loop.end] : null);
    await backend.deckSeek(now());
  } catch (err) {
    const failure = toFailure(err);
    if (turn === opening) set({ silent: failure.code });
  }
}

export function close() {
  remember();
  opening++;
  asked++;
  setPlaying(false);
  set({ song: null, duration: 0, loop: null, how: PLAIN, beats: [], holding: false });
  hold(0);
  // The song it had is still loaded, and may still be playing.
  void backend.deckPause();
}

export async function play() {
  const { song, silent, duration } = get();
  if (!song) return;
  if (silent) {
    // There may be something to play through by now.
    await open(song, duration, now());
    if (get().silent || get().song !== song) return;
  }
  asked++;
  stopped = false;
  if (now() >= get().duration - 0.01) hold(0);
  await backend.deckPlay();
  setPlaying(true);
}

export async function pause() {
  asked++;
  stopped = true;
  setPlaying(false);
  emit(now());
  await backend.deckPause();
}

export const toggle = () => (get().playing ? pause() : play());

export async function seek(seconds: number) {
  asked++;
  const to = Math.min(Math.max(0, seconds), get().duration);
  hold(to);
  emit(to);
  await backend.deckSeek(to);
}

/** Stops, and goes back to the start. */
export async function stop() {
  await pause();
  await seek(0);
}

export const skip = (seconds: number) => seek(now() + seconds);

/** Slower, faster, higher or lower. It's only how the song is played: stems stay as they are. */
export function vary(change: Partial<Varispeed>) {
  const how = { ...get().how, ...change };
  how.speed = Math.min(FASTEST, Math.max(SLOWEST, Math.round(how.speed * 100) / 100));
  how.semitones = Math.min(12, Math.max(-12, Math.round(how.semitones)));
  asked++; // An answer from before would be ahead or behind.
  hold(now());
  set({ how });
  void backend.deckVarispeed(how);
}
export const faster = (by: number) => vary({ speed: get().how.speed + by });
export const higher = (by: number) => vary({ semitones: get().how.semitones + by });

/** Tells the player where a song's beats are, once they're known. */
export function setBeats(song: string, beats: number[]) {
  if (get().song === song) set({ beats });
  const memory = memories.get(song);
  if (memory) memory.beats = beats;
}

/** `final` is false while an edge is being dragged, so the player needn't follow each step. */
export function setLoop(loop: Loop | null, final = true, holding = false) {
  set({ loop, holding });
  if (final) void backend.deckLoop(loop?.on ? [loop.start, loop.end] : null);
}

export const clearLoop = () => setLoop(null);

export function toggleLoop() {
  const { loop, duration, beats } = get();
  if (loop) return setLoop({ ...loop, on: !loop.on });
  if (duration <= 0) return;
  const music = bars(beats, now());
  if (music) return setLoop({ ...music, on: true });
  // Eight seconds from here is a fair guess until someone drags the edges.
  const start = Math.min(now(), Math.max(0, duration - 8));
  setLoop({ start, end: Math.min(duration, start + 8), on: true });
}

export function markLoop(edge: "start" | "end") {
  const { loop, duration, beats } = get();
  const at = snap(beats, now());
  const range = { start: loop?.start ?? 0, end: loop?.end ?? duration, [edge]: at };
  if (range.end - range.start < 0.1) {
    if (edge === "start") range.end = duration;
    else range.start = 0;
  }
  setLoop({ ...range, on: true });
}

/** A press has to move this many pixels to draw a loop. Hands slip a few when they click. */
export const SLIP = 10;

/** The loop drawn from one time to another, or null when it was only a click. */
export function drawn(from: number, to: number, pixels: number, free = false): Loop | null {
  if (Math.abs(pixels) < SLIP || from === to) return null;
  return onBeats({ start: Math.min(from, to), end: Math.max(from, to), on: true }, free);
}

/** A loop drawn by hand, moved onto the beats unless `free`. */
export const onBeats = (loop: Loop, free = false) => (free ? loop : snapRange(get().beats, loop));

/* The mix */

export const controlOf = (id: StemId) => get().controls[id] ?? FLAT;

/** Which lanes are heard: every one that isn't muted, or only the soloed ones. */
export function audible(lanes: Lane[], controls: State["controls"], id: StemId): boolean {
  const control = controls[id] ?? FLAT;
  const solo = lanes.some((lane) => controls[lane.id]?.solo);
  return solo ? control.solo : !control.mute;
}

export function mixOf(layout: Layout, state: Pick<State, "controls" | "original">, volume: number): Mix {
  const lanes = LANES[layout];
  const stems = Object.fromEntries(
    SOURCES.map((source) => {
      const lane = lanes.find((l) => l.sources.includes(source)) as Lane;
      const { gain } = state.controls[lane.id] ?? FLAT;
      return [source, { gain, audible: audible(lanes, state.controls, lane.id) }];
    }),
  ) as Record<Source, { gain: number; audible: boolean }>;
  // Hearing is roughly logarithmic, so the slider is too.
  return { volume: (volume / 100) ** 2, original: state.original, stems };
}

function sendMix() {
  const { layout, volume } = useSettings.getState();
  void backend.deckMix(mixOf(layout, get(), volume));
}
useSettings.subscribe((after, before) => {
  if (after.layout !== before.layout || after.volume !== before.volume) sendMix();
});

export function control(id: StemId, change: Partial<Control>) {
  set((s) => ({ controls: { ...s.controls, [id]: { ...(s.controls[id] ?? FLAT), ...change } } }));
  sendMix();
}

/** The mix as a file is made from it: what's heard, but not the volume it's played at. */
export function levels(layout: Layout): [Source, number][] {
  const { stems } = mixOf(layout, { controls: get().controls, original: false }, 100);
  return SOURCES.map((source) => [source, stems[source].audible ? stems[source].gain : 0]);
}

export function resetMix() {
  set({ controls: {} });
  sendMix();
}

export function compare(original = !get().original) {
  set({ original });
  sendMix();
}
