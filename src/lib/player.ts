// What's playing, and how the stems are mixed.
//
// The Rust player is the only clock. Its position is asked for eight times a second, and the
// playhead glides between answers. That part comes from Prisjam's useTransport.ts (MIT OR
// Apache-2.0), commit 997636c, as a store here instead of a hook, without speed or count-in.
import { create } from "zustand";
import { backend, type Mix, type Status, toFailure } from "./backend.ts";
import { useSettings } from "./settings.ts";
import { LANES, type Lane, type Layout, type Source, SOURCES, type StemId } from "./stems.ts";

export type Control = { gain: number; mute: boolean; solo: boolean };
export type Loop = { start: number; end: number; on: boolean };
const FLAT: Control = { gain: 1, mute: false, solo: false };

type State = {
  song: string | null;
  duration: number;
  playing: boolean;
  /** Hear the original instead of the stems. */
  original: boolean;
  controls: Partial<Record<StemId, Control>>;
  loop: Loop | null;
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
  holding: false,
  silent: null,
}));
const get = usePlayer.getState;
const set = usePlayer.setState;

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
  const { playing, duration, loop } = get();
  if (!playing) return base.position;
  const guess = Math.min(duration, base.position + (performance.now() - base.at) / 1000);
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

/** Loads a song that has been read. Stems join in as they're found. */
export async function open(song: string, duration: number, at = 0) {
  const turn = ++opening;
  asked++;
  setPlaying(false);
  hold(at);
  const same = get().song === song;
  set(same ? { duration } : { song, duration, original: false, controls: {}, loop: null, holding: false });
  emit(at);
  sendMix();
  try {
    await backend.deckLoad(song);
    if (turn !== opening) return;
    set({ silent: null });
    sendMix();
    const { loop } = get();
    await backend.deckLoop(loop?.on ? [loop.start, loop.end] : null);
    await backend.deckSeek(now());
  } catch (err) {
    const failure = toFailure(err);
    if (turn === opening) set({ silent: failure.code });
  }
}

export function close() {
  opening++;
  asked++;
  setPlaying(false);
  set({ song: null, duration: 0, loop: null, holding: false });
  hold(0);
}

export async function play() {
  if (!get().song || get().silent) return;
  asked++;
  if (now() >= get().duration - 0.01) hold(0);
  await backend.deckPlay();
  setPlaying(true);
}

export async function pause() {
  asked++;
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

export const skip = (seconds: number) => seek(now() + seconds);

/** `final` is false while an edge is being dragged, so the player needn't follow each step. */
export function setLoop(loop: Loop | null, final = true, holding = false) {
  set({ loop, holding });
  if (final) void backend.deckLoop(loop?.on ? [loop.start, loop.end] : null);
}

export function toggleLoop() {
  const { loop, duration } = get();
  if (loop) return setLoop({ ...loop, on: !loop.on });
  if (duration <= 0) return;
  // Eight seconds from here is a fair guess until someone drags the edges.
  const start = Math.min(now(), Math.max(0, duration - 8));
  setLoop({ start, end: Math.min(duration, start + 8), on: true });
}

export function markLoop(edge: "start" | "end") {
  const { loop, duration } = get();
  const at = now();
  const range = { start: loop?.start ?? 0, end: loop?.end ?? duration, [edge]: at };
  if (range.end - range.start < 0.1) {
    if (edge === "start") range.end = duration;
    else range.start = 0;
  }
  setLoop({ ...range, on: true });
}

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

export function resetMix() {
  set({ controls: {} });
  sendMix();
}

export function compare(original = !get().original) {
  set({ original });
  sendMix();
}
