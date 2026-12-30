// Loops and saving, with the real stores and the stand-in for the Rust side. They're loaded by
// Vite, as the interface is, because Node alone can't read the words or pick the stand-in.
import assert from "node:assert/strict";
import path from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { toast } from "sonner";
import { createServer, type ViteDevServer } from "vite";
import type { ExportOptions, Exported } from "./backend.ts";

const root = path.join(import.meta.dirname, "../..");
const LENGTH = 198;
/** One beat at 90 BPM, as in the export that came out 0.67 seconds long. */
const BEAT = { start: 108.11032167836635, end: 108.77700270868326, on: true };
const LONG = { start: 60, end: 75, on: true };

let server: ViteDevServer;
let player: typeof import("./player.ts");
let songs: typeof import("./songs.ts");
let toasts: string[];
let sent: { options: ExportOptions; saved: Exported }[];

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
async function until(check: () => unknown) {
  for (let i = 0; i < 1000 && !check(); i++) await wait(20);
  assert.ok(check(), "it never happened");
}
const state = () => songs.useSongs.getState();
const loop = () => player.usePlayer.getState().loop;
const song = () => state().songs[0]?.id ?? "";

/** Presses save, and waits for the files. */
async function saved(press: (id: string) => unknown) {
  const count = sent.length;
  press(song());
  await until(() => sent.length > count && !state().songs[0]?.saving);
  const last = sent.at(-1);
  assert.ok(last);
  return { ...last, seconds: last.saved.frames / last.saved.sampleRate, said: toasts.at(-1) ?? "" };
}

before(async () => {
  Object.assign(globalThis, {
    requestAnimationFrame: (run: () => void) => setTimeout(run, 16),
    cancelAnimationFrame: clearTimeout,
    location: { search: "?state=done" },
  });
  const quiet = { middlewareMode: true, hmr: false, ws: false, watch: null } as const;
  server = await createServer({ root, mode: "mock", appType: "custom", logLevel: "error", server: quiet });
  const load = <T>(file: string) => server.ssrLoadModule(`/src/lib/${file}`) as Promise<T>;
  player = await load("player.ts");
  songs = await load("songs.ts");
  const { backend } = await load<typeof import("./backend.ts")>("backend.ts");
  const exportSong = backend.exportSong;
  sent = [];
  backend.exportSong = async (...args) => {
    const saved = await exportSong(...args);
    sent.push({ options: args[3], saved });
    return saved;
  };
  toasts = [];
  toast.success = (text) => toasts.push(String(text));
  await songs.findModel();
  await songs.addPaths(["/music/One.wav", "/music/Two.wav"]);
  await until(() => state().songs.every((one) => one.phase === "done"));
});
after(() => server.close());
beforeEach(() => {
  songs.select(song());
  player.clearLoop();
  songs.useSongs.setState({ brief: null });
});

test("with no loop, the full song is saved", async () => {
  const { options, seconds, said } = await saved(songs.saveStems);
  assert.equal(options.range, null);
  assert.equal(seconds, LENGTH);
  assert.equal(said, "6 stems saved. Full song, 3:18.");
});

test("a loop that's on doesn't change what's saved until it's chosen", async () => {
  for (const loop of [BEAT, LONG]) {
    player.setLoop(loop);
    for (const press of [songs.saveStems, songs.saveMix, songs.saveKaraoke]) {
      const { options, seconds } = await saved(press);
      assert.equal(options.range, null);
      assert.equal(seconds, LENGTH);
    }
  }
});

test("only the loop is saved when that's chosen, and only once", async () => {
  for (const press of [songs.saveStems, songs.saveMix, songs.saveKaraoke]) {
    player.setLoop(LONG);
    songs.useSongs.setState({ onlyLoop: true });
    const first = await saved(press);
    assert.deepEqual(first.options.range, [60, 75]);
    assert.equal(first.seconds, 15);
    assert.match(first.said, /Loop only, 15\.0 sec\.$/);
    assert.equal((await saved(press)).options.range, null, "the next one is the full song again");
  }
});

test("a loop that's off can't be saved", async () => {
  player.setLoop(LONG);
  songs.useSongs.setState({ onlyLoop: true });
  player.toggleLoop();
  assert.equal(state().onlyLoop, false);
  assert.equal((await saved(songs.saveStems)).options.range, null);
});

test("a loop under 2 seconds asks first", async () => {
  player.setLoop(BEAT);
  songs.useSongs.setState({ onlyLoop: true });
  const count = sent.length;
  songs.saveStems(song());
  await wait(700);
  assert.equal(sent.length, count, "it saved without asking");
  const { brief } = state();
  assert.deepEqual(brief?.options.range, [BEAT.start, BEAT.end]);
  const { seconds, said } = await saved((id) => songs.save(id, { ...brief?.options, sure: true }));
  assert.ok(Math.abs(seconds - 0.667) < 0.001);
  assert.equal(said, "6 stems saved. Loop only, 0.7 sec.");

  songs.useSongs.setState({ brief: null, onlyLoop: true });
  player.setLoop({ start: 60, end: 62, on: true });
  await saved(songs.saveStems);
  assert.equal(state().brief, null, "2 seconds is long enough");
});

test("another song has no loop, and neither does the first one afterwards", () => {
  player.setLoop(LONG);
  songs.useSongs.setState({ onlyLoop: true });
  songs.select(state().songs[1]?.id ?? "");
  assert.equal(loop(), null);
  assert.equal(state().onlyLoop, false);
  songs.select(song());
  assert.equal(loop(), null);
});

test("a click only moves the playhead, even when the hand slips", () => {
  for (const pixels of [0, 1, 5, -5, player.SLIP - 1]) {
    assert.equal(player.drawn(108.1, 108.1 + pixels / 4, pixels), null);
  }
  assert.ok(player.drawn(100, 110, player.SLIP));
  assert.ok((player.drawn(110, 100, -40)?.start ?? 0) < 101, "drawing backwards works too");
  songs.goTo(50);
  assert.equal(player.now(), 50);
  songs.stopAt(70);
  assert.equal(player.now(), 70);
  assert.equal(loop(), null);
});
