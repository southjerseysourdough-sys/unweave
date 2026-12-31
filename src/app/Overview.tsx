// The whole song in one strip, drawn by wavesurfer.js from peaks that Rust worked out.
// It never plays anything. The Rust player is the only clock.
import { useEffect, useRef } from "react";
import WaveSurfer from "wavesurfer.js";
import RegionsPlugin, { type Region } from "wavesurfer.js/plugins/regions";
import { t } from "@/lib/i18n";
import { onBeats, onPosition, SLIP, setLoop, usePlayer } from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { goTo, isRunning, type Song } from "@/lib/songs";
import { useTimeline } from "@/lib/timeline";
import { isZoomed } from "@/lib/view";
import { LoopTag } from "./LoopTag";

const tint = (percent: number) => `color-mix(in srgb, var(--foreground) ${percent}%, transparent)`;
const REGION = tint(13);

export function Overview({ song }: { song: Song }) {
  const box = useRef<HTMLDivElement>(null);
  const cursor = useRef<HTMLDivElement>(null);
  const loop = usePlayer((s) => s.loop);
  const view = useTimeline((s) => s.view);
  const shown = useRef<{ regions: ReturnType<typeof RegionsPlugin.create>; region: Region | null } | null>(null);
  const { waves, duration } = song;
  const theme = useSettings((s) => s.theme);

  // biome-ignore lint/correctness/useExhaustiveDependencies: another theme has another color to draw with
  useEffect(() => {
    if (!box.current || !waves || !duration) return;
    const regions = RegionsPlugin.create();
    const style = getComputedStyle(box.current);
    const color = style.getPropertyValue("--muted-foreground").trim();
    const surfer = WaveSurfer.create({
      container: box.current,
      height: 44,
      peaks: [Float32Array.from(waves.original, (v) => v / 255)],
      duration,
      waveColor: color,
      progressColor: color,
      cursorWidth: 0,
      barWidth: 2,
      barGap: 1,
      barRadius: 2,
      plugins: [regions],
    });
    shown.current = { regions, region: null };
    surfer.on("click", (x) => goTo(x * duration));
    // Less than this is a click, which only goes somewhere.
    regions.enableDragSelection({ color: REGION }, SLIP);
    // Alt leaves the edges where they're dropped.
    let free = false;
    const watch = (event: PointerEvent) => {
      free = event.altKey;
    };
    window.addEventListener("pointerup", watch, true);
    const width = () => box.current?.clientWidth ?? 0;
    const changed = (region: Region, made = false) => {
      const { loop: now } = usePlayer.getState();
      if (now && Math.abs(now.start - region.start) < 0.001 && Math.abs(now.end - region.end) < 0.001) return;
      if (region.end - region.start < 0.1 || (made && ((region.end - region.start) / duration) * width() < SLIP)) {
        region.remove();
        if (shown.current) shown.current.region = null;
        return setLoop(null);
      }
      const loop = onBeats({ start: region.start, end: region.end, on: true }, free);
      // Where the beats put it can be where it was, and then nothing else would move it back.
      region.setOptions({ start: loop.start, end: loop.end });
      setLoop(loop);
    };
    regions.on("region-created", (region) => {
      const known = shown.current;
      if (!known || known.region === region) return;
      known.region?.remove();
      known.region = region;
      changed(region, true);
    });
    regions.on("region-updated", (region) => changed(region));
    return () => {
      shown.current = null;
      window.removeEventListener("pointerup", watch, true);
      surfer.destroy();
    };
  }, [waves, duration, theme]);

  // The loop can also change on the ruler, or from the keyboard.
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new song or theme has a new strip
  useEffect(() => {
    const known = shown.current;
    if (!known) return;
    if (!loop) {
      known.region?.remove();
      known.region = null;
    } else {
      const { region } = known;
      const options = { start: loop.start, end: loop.end, color: loop.on ? REGION : tint(4) };
      if (region) region.setOptions(options);
      else {
        // `region-created` fires inside this call, so it's told which one to expect.
        const added = known.regions.addRegion({ ...options, drag: true, resize: true });
        known.region = added;
      }
    }
  }, [loop, waves, duration, theme]);

  useEffect(
    () =>
      onPosition((seconds) => {
        if (cursor.current && duration) cursor.current.style.left = `${(seconds / duration) * 100}%`;
      }),
    [duration],
  );

  const part = (from: number, to: number) => ({
    left: `${(from / (duration ?? 1)) * 100}%`,
    width: `${((to - from) / (duration ?? 1)) * 100}%`,
  });
  return (
    <div className="border-b px-4 pt-2 pb-2.5">
      <div className="overview relative" title={t("player.overview")}>
        <div className="h-11" ref={box} />
        <div className="pointer-events-none absolute inset-y-0 left-0 z-10 w-px bg-foreground" ref={cursor} />
        {duration ? <LoopTag from={0} span={duration} /> : null}
        {duration && isZoomed(view, duration) ? (
          <div
            className="pointer-events-none absolute -inset-y-1 rounded-md border border-foreground/60"
            style={part(view.start, view.start + view.span)}
          />
        ) : null}
        {duration && isRunning(song) ? (
          <div className="absolute inset-x-0 -bottom-1.5 h-[3px] overflow-hidden rounded-full bg-secondary">
            {song.quick ? (
              <div
                className="absolute inset-y-0 bg-muted-foreground"
                style={part(song.quick.start, song.quick.end)}
              />
            ) : null}
            <div
              className="absolute inset-y-0 rounded-full bg-foreground transition-[width] duration-500"
              style={part(0, song.until)}
            />
          </div>
        ) : null}
      </div>
    </div>
  );
}
