import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { test } from "node:test";
import { formatSize, formatTime, gainText, roundUp } from "./display.ts";
import { bars, keyParts, snap, snapRange } from "./music.ts";
import { audible, mixOf } from "./player.ts";
import { clean, DEFAULTS } from "./settings.ts";
import { LANES, SOURCES } from "./stems.ts";
import { clampView, fit, reveal, tickStep, zoomAt } from "./view.ts";
import { merge, newWaves } from "./waves.ts";

test("every layout uses every source once", () => {
  for (const lanes of Object.values(LANES)) {
    assert.deepEqual(lanes.flatMap((lane) => lane.sources).sort(), [...SOURCES].sort());
  }
  // The engine names a lane's waveform by what it adds up.
  assert.equal(LANES.two[1]?.key, "drums+bass+guitar+piano+other");
  assert.equal(LANES.four[3]?.key, "guitar+piano+other");
});

test("solo wins over mute, and works on a whole lane", () => {
  const flat = { gain: 1, mute: false, solo: false };
  assert.equal(audible(LANES.six, {}, "bass"), true);
  assert.equal(audible(LANES.six, { bass: { ...flat, mute: true } }, "bass"), false);
  assert.equal(audible(LANES.six, { vocals: { ...flat, solo: true } }, "bass"), false);
  assert.equal(audible(LANES.six, { bass: { gain: 1, mute: true, solo: true } }, "bass"), true);
  const mix = mixOf("two", { original: false, controls: { vocals: { ...flat, mute: true }, instrumental: { ...flat, gain: 0.5 } } }, 100);
  assert.deepEqual(mix.stems.vocals, { gain: 1, audible: false });
  for (const source of LANES.two[1]?.sources ?? []) assert.deepEqual(mix.stems[source], { gain: 0.5, audible: true });
  assert.equal(mix.volume, 1);
});

test("keys move and are spelled like charts", () => {
  const name = (tonic: number, minor: boolean, by = 0) => keyParts({ tonic, minor }, by).tonic;
  assert.equal(name(9, true), "A");
  assert.equal(name(9, true, 1), "B♭");
  assert.equal(name(9, true, -12), "A");
  assert.equal(name(6, false), "F♯");
  assert.equal(name(3, true), "E♭");
  assert.equal(name(11, false), "B");
});

test("loops land on beats", () => {
  const beats = Array.from({ length: 40 }, (_, i) => 5 + i / 2);
  assert.equal(snap(beats, 7.2), 7);
  assert.equal(snap(beats, 7.3), 7.5);
  assert.equal(snap(beats, 1), 1, "an intro without beats is left alone");
  assert.equal(snap([], 7.2), 7.2);
  assert.deepEqual(snapRange(beats, { start: 6.1, end: 9.9, on: true }), { start: 6, end: 10, on: true });
  assert.deepEqual(snapRange(beats, { start: 6.1, end: 6.2 }), { start: 6, end: 6.5 });
  assert.deepEqual(snapRange([], { start: 6.1, end: 6.2 }), { start: 6.1, end: 6.2 });
  assert.deepEqual(bars(beats, 7.1), { start: 7, end: 15 });
  assert.equal(bars(beats, 24), null);
  assert.equal(bars([], 3), null);
});

test("damaged settings fall back one by one", () => {
  assert.deepEqual(clean(null), DEFAULTS);
  assert.deepEqual(clean("nonsense"), DEFAULTS);
  const kept = clean({ midi: "loud", zip: 1, layout: "four", format: "mp3", volume: 900, exactSum: true, device: "tpu", folder: "" });
  assert.deepEqual(kept, { ...DEFAULTS, layout: "four", exactSum: true });
});

test("stretches of waveform join without a dip", () => {
  const waves = newWaves(new Array(10).fill(0), 50);
  merge(waves, { from: 2, lanes: { vocals: [9, 9, 9] } }); // Quick Listen.
  merge(waves, { from: 0, lanes: { vocals: [1, 2, 3, 4] } }, true);
  merge(waves, { from: 3, lanes: { vocals: [2, 5, 6] } }, true);
  assert.deepEqual([...(waves.lanes.get("vocals") ?? [])], [1, 2, 3, 4, 5, 6, 0, 0, 0, 0]);
  merge(waves, { from: 8, lanes: { vocals: [7, 7, 7, 7] } }, true);
  assert.equal(waves.lanes.get("vocals")?.length, 10);
});

test("the timeline stays inside the song", () => {
  assert.deepEqual(clampView({ start: -5, span: 500 }, 200), { start: 0, span: 200 });
  const close = zoomAt(fit(200), 0.5, 100, 200);
  assert.deepEqual(close, { start: 50, span: 100 });
  assert.equal(reveal(close, 100, 200), close);
  assert.equal(reveal(close, 199, 200).start, 100);
  assert.ok((tickStep(200, 800) / 200) * 800 >= 76);
});

test("numbers read well", () => {
  assert.equal(formatTime(83.4), "1:23.4");
  assert.equal(formatTime(3683, 0), "1:01:23");
  assert.equal(formatSize(114_560_280), "115 MB");
  assert.equal(gainText(1), "0 dB");
  assert.equal(gainText(0.5), "−6.0 dB");
  assert.equal(gainText(0), "−∞ dB");
  // Turning a song down by what's shown has to be enough.
  for (const over of [0.01, 0.1, 0.149, 1.63]) assert.ok(roundUp(over) > over);
});

test("translations are complete enough to use", () => {
  const folder = path.join(import.meta.dirname, "../locales");
  const read = (file: string): Record<string, string> => JSON.parse(fs.readFileSync(path.join(folder, file), "utf8"));
  const english = read("en.json");
  const holes = (text = "") => (text.match(/\{\w+\}/g) ?? []).sort().join();
  for (const file of fs.readdirSync(folder)) {
    for (const [key, text] of Object.entries(read(file))) {
      const original = english[key] ?? english[key.replace(/\.\w+$/, ".other")];
      assert.ok(original !== undefined, `${file} has ${key}, which en.json doesn't`);
      assert.equal(holes(text), holes(original), `${file}: ${key} needs the same {names} as English`);
    }
  }
  // Every phrase the interface asks for by name exists.
  const source = fs
    .readdirSync(path.join(folder, ".."), { recursive: true, encoding: "utf8" })
    .filter((file) => /\.tsx?$/.test(file) && !file.endsWith(".test.ts"))
    .map((file) => fs.readFileSync(path.join(folder, "..", file), "utf8"))
    .join("\n");
  for (const [, key = ""] of source.matchAll(/\bt\("([\w.]+)"/g)) {
    assert.ok(english[key] ?? english[`${key}.other`], `en.json is missing ${key}`);
  }
});
