// The lanes: controls on the left, waveforms on the right, one ruler and one playhead.
// Dragging the ruler to loop, wheel zoom and following the playhead come from Prisjam's
// Lanes.tsx (MIT OR Apache-2.0), commit 997636c.
import { GripVertical, Loader2, Maximize2, ZoomIn, ZoomOut } from "lucide-react";
import { type PointerEvent, type RefObject, useEffect, useMemo, useRef, useState } from "react";
import { Slider } from "@/components/ui/slider";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { formatTime, gainText } from "@/lib/display";
import { t } from "@/lib/i18n";
import { audible, control, drawn, onPosition, SLIP, setLoop, usePlayer } from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { goTo, type Song, stopAt } from "@/lib/songs";
import { LANES, type Lane, threadColor } from "@/lib/stems";
import { fitAll, follow, pan, useTimeline, zoom } from "@/lib/timeline";
import { cn } from "@/lib/utils";
import { isZoomed, tickStep } from "@/lib/view";
import { useDragOut } from "./dragOut";
import { IconButton } from "./IconButton";
import { LoopTag } from "./LoopTag";
import { StemIcon } from "./StemIcon";
import { Wave } from "./Wave";

export const CONTROLS = 236;
export const RULER = 26;

function Letter({
  label,
  keys,
  on,
  className,
  onClick,
  children,
}: {
  label: string;
  keys: string;
  on: boolean;
  className: string;
  onClick: () => void;
  children: string;
}) {
  return (
    <button
      aria-label={label}
      aria-pressed={on}
      className={cn(
        "grid size-6 place-items-center rounded-full border text-[11px] font-semibold focus-mark transition-colors",
        on ? className : "border-input/70 text-muted-foreground hover:border-foreground hover:text-foreground",
      )}
      onClick={onClick}
      title={`${label} (${keys})`}
      type="button"
    >
      {children}
    </button>
  );
}

function Controls({ lane, number, song, heard }: { lane: Lane; number: number; song: Song; heard: boolean }) {
  const state = usePlayer((s) => s.controls[lane.id]);
  const { gain, solo, mute } = state ?? { gain: 1, solo: false, mute: false };
  const name = t(`stem.${lane.id}`);
  const ready = song.phase === "done";
  const drag = useDragOut(song.id, lane.id);
  return (
    <div className="flex min-w-0 flex-col justify-center gap-1.5 pr-4 pl-3" style={{ width: CONTROLS }}>
      <div className="flex items-center gap-1.5">
        <Tooltip>
          <TooltipTrigger
            render={
              // biome-ignore lint/a11y/noStaticElementInteractions: saving does the same from the keyboard
              <div
                className={cn(
                  "-ml-1.5 flex min-w-0 flex-1 items-center gap-2 rounded-md py-0.5 pr-2 pl-1",
                  ready && "cursor-grab hover:bg-secondary active:cursor-grabbing",
                )}
                onPointerDown={ready ? drag.onPointerDown : undefined}
              />
            }
          >
            {drag.preparing ? (
              <Loader2 aria-hidden className="size-3.5 animate-spin" />
            ) : (
              <GripVertical
                aria-hidden
                className={cn("size-3.5 shrink-0", ready ? "text-muted-foreground" : "text-border")}
              />
            )}
            <StemIcon
              className="size-[18px] shrink-0"
              id={lane.id}
              strokeWidth={1.9}
              style={{ color: threadColor(lane.id) }}
            />
            <span className={cn("truncate text-[14px] font-medium", !heard && "text-muted-foreground")}>{name}</span>
          </TooltipTrigger>
          <TooltipContent side="bottom">
            {lane.id === "piano" ? t("stem.weak") : ready ? t("drag.stem", { stem: name }) : t("save.notReady")}
          </TooltipContent>
        </Tooltip>
        <Letter
          className="border-transparent bg-foreground text-background"
          keys={String(number)}
          label={t("lane.solo", { stem: name })}
          on={solo}
          onClick={() => control(lane.id, { solo: !solo })}
        >
          S
        </Letter>
        <Letter
          className="border-destructive bg-destructive/20 text-destructive"
          keys={`Shift+${number}`}
          label={t("lane.mute", { stem: name })}
          on={mute}
          onClick={() => control(lane.id, { mute: !mute })}
        >
          M
        </Letter>
      </div>
      <div className="flex items-center gap-2 pl-[22px]">
        <Slider
          aria-label={t("lane.volume", { stem: name })}
          max={150}
          onDoubleClick={() => control(lane.id, { gain: 1 })}
          onValueChange={(v) => control(lane.id, { gain: Number(v) / 100 })}
          style={{ "--slider": heard ? threadColor(lane.id) : "var(--border)" } as React.CSSProperties}
          value={Math.round(gain * 100)}
        />
        <span className="w-14 shrink-0 text-right font-mono text-[11px] text-muted-foreground tabular-nums">
          {gainText(gain)}
        </span>
      </div>
    </div>
  );
}

/** In the corner beside the ruler, because that's what it changes. */
function Zoom() {
  const duration = usePlayer((s) => s.duration);
  const zoomed = useTimeline((s) => isZoomed(s.view, duration));
  return (
    <div className="flex shrink-0 items-center justify-end gap-1 border-b pr-3" style={{ height: RULER }}>
      <IconButton disabled={!zoomed} keys="−" label={t("player.zoomOut")} onClick={() => zoom(1.6)} size="icon-xs">
        <ZoomOut />
      </IconButton>
      <IconButton keys="+" label={t("player.zoomIn")} onClick={() => zoom(1 / 1.6)} size="icon-xs">
        <ZoomIn />
      </IconButton>
      <IconButton disabled={!zoomed} keys="0" label={t("player.fit")} onClick={fitAll} size="icon-xs">
        <Maximize2 />
      </IconButton>
    </div>
  );
}

const percent = (value: number) => `${value * 100}%`;

function Ruler({ width, box }: { width: number; box: RefObject<HTMLDivElement | null> }) {
  const view = useTimeline((s) => s.view);
  const duration = usePlayer((s) => s.duration);
  const beats = usePlayer((s) => s.beats);
  const step = tickStep(view.span, width);
  // Only when they're far enough apart to aim at.
  const inView = beats.filter((at) => at >= view.start && at <= view.start + view.span);
  const marks = inView.length > 1 && width / inView.length > 9 ? inView : [];
  const ticks = [];
  for (let i = Math.ceil(view.start / step); i * step <= view.start + view.span; i++) ticks.push(i * step);

  const secondsAt = (x: number) => {
    const rect = box.current?.getBoundingClientRect();
    if (!rect) return 0;
    return Math.min(duration, Math.max(0, view.start + ((x - rect.left) / rect.width) * view.span));
  };
  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    const from = secondsAt(event.clientX);
    const pressed = event.clientX;
    let dragged = false;
    const range = (e: globalThis.PointerEvent) =>
      drawn(from, secondsAt(e.clientX), e.clientX - pressed, e.altKey);
    const move = (e: globalThis.PointerEvent) => {
      if (Math.abs(e.clientX - pressed) >= SLIP) dragged = true;
      if (dragged) setLoop(range(e), false);
    };
    const up = (e: globalThis.PointerEvent) => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      const loop = range(e);
      // Going back to where it began is a way to change your mind.
      if (dragged) setLoop(loop);
      goTo(loop?.start ?? from);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
  };
  return (
    <div
      className="relative cursor-text border-b select-none"
      onPointerDown={onPointerDown}
      style={{ height: RULER }}
      title={t(beats.length > 0 ? "player.loopBeats" : "player.loopHint")}
    >
      {marks.map((at) => (
        <span
          aria-hidden
          className="absolute bottom-0 h-[5px] w-px bg-muted-foreground/70"
          key={`beat ${at}`}
          style={{ left: percent((at - view.start) / view.span) }}
        />
      ))}
      {ticks.map((at) => (
        <span
          className="absolute top-0 h-full border-l border-input/40 pt-1.5 pl-1.5 font-mono text-[10.5px] leading-none text-muted-foreground"
          key={at}
          style={{ left: percent((at - view.start) / view.span) }}
        >
          {(at - view.start) / view.span < 1 - 44 / width ? formatTime(at, step < 1 ? 1 : 0) : null}
        </span>
      ))}
    </div>
  );
}

export function Lanes({ song, box }: { song: Song; box: RefObject<HTMLDivElement | null> }) {
  const layout = useSettings((s) => s.layout);
  const view = useTimeline((s) => s.view);
  const controls = usePlayer((s) => s.controls);
  const original = usePlayer((s) => s.original);
  const loop = usePlayer((s) => s.loop);
  const playhead = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const lanes = LANES[layout];

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    // Not a React handler, because those can't stop the page from zooming.
    const wheel = (event: WheelEvent) => {
      const { view: now } = useTimeline.getState();
      const rect = element.getBoundingClientRect();
      event.preventDefault();
      if (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
        pan((((event.deltaX || event.deltaY) / rect.width) * now.span) / 1.5);
      } else {
        zoom(1.0016 ** event.deltaY, now.start + ((event.clientX - rect.left) / rect.width) * now.span);
      }
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => {
      observer.disconnect();
      element.removeEventListener("wheel", wheel);
    };
  }, [box]);

  useEffect(
    () =>
      onPosition((seconds) => {
        if (usePlayer.getState().playing) follow(seconds);
        const { view: now } = useTimeline.getState();
        const x = ((seconds - now.start) / now.span) * width;
        const line = playhead.current;
        if (!line) return;
        line.style.transform = `translateX(${x}px)`;
        line.style.visibility = x < -1 || x > width + 1 ? "hidden" : "visible";
      }),
    // A new view moves the playhead even while it's paused.
    // biome-ignore lint/correctness/useExhaustiveDependencies: view is read inside
    [width, view],
  );

  const at = useMemo(() => (seconds: number) => percent((seconds - view.start) / view.span), [view]);
  const { waves } = song;
  return (
    <section aria-label={t("lane.lanes")} className="flex min-h-0 flex-1">
      <div className="flex shrink-0 flex-col border-r">
        <Zoom />
        {lanes.map((lane, i) => (
          <div className="flex min-h-0 flex-1 border-b border-border/60 last:border-b-0" key={lane.id}>
            <Controls
              heard={!original && audible(lanes, controls, lane.id)}
              lane={lane}
              number={i + 1}
              song={song}
            />
          </div>
        ))}
      </div>
      <div className="relative flex min-w-0 flex-1 flex-col overflow-hidden bg-track" ref={box}>
        <Ruler box={box} width={width} />
        {/* biome-ignore lint/a11y/noStaticElementInteractions: the arrow keys and the overview do this too */}
        {/* biome-ignore lint/a11y/useKeyWithClickEvents: as above */}
        <div
          className="flex min-h-0 flex-1 flex-col"
          onClick={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            stopAt(view.start + ((event.clientX - rect.left) / rect.width) * view.span);
          }}
        >
          {lanes.map((lane) => (
            <div className="min-h-0 flex-1 border-b border-border/60 py-1 last:border-b-0" key={lane.id}>
              <div className="wave h-full">
                <Wave
                  color={`--${lane.id}`}
                  dim={original || !audible(lanes, controls, lane.id)}
                  drawn={song.drawn}
                  gain={controls[lane.id]?.gain ?? 1}
                  peaks={waves?.lanes.get(lane.key)}
                  perSecond={waves?.perSecond ?? 50}
                  view={view}
                />
              </div>
            </div>
          ))}
        </div>
        {loop ? (
          <div
            className={cn(
              "pointer-events-none absolute inset-y-0 border-x",
              loop.on ? "border-foreground/50 bg-foreground/[0.055]" : "border-input/50 border-dashed",
            )}
            style={{ left: at(loop.start), width: percent((loop.end - loop.start) / view.span) }}
          />
        ) : null}
        <LoopTag from={view.start} long span={view.span} />
        <div
          className="pointer-events-none absolute inset-y-0 left-0 z-10 w-px bg-foreground before:absolute before:-left-[4.5px] before:top-0 before:size-2.5 before:rounded-b-full before:bg-foreground"
          ref={playhead}
        />
      </div>
    </section>
  );
}
