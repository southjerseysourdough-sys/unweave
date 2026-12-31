// The middle of the window, and the one big animation: a cord that comes apart into lanes.
import { RotateCw } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { failureText, t } from "@/lib/i18n";
import { usePlayer } from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { isRunning, retry, type Song, useSelected, useSongs } from "@/lib/songs";
import { LANES, SOURCES, threadColor } from "@/lib/stems";
import { useTimeline } from "@/lib/timeline";
import Unravel from "@/vendor/react-bits/Unravel";
import { Empty } from "./Empty";
import { Header } from "./Header";
import { CONTROLS, Lanes, RULER } from "./Lanes";
import { ModelCard } from "./ModelCard";
import { panel, quick } from "./motion";
import { Overview } from "./Overview";
import { Status } from "./Status";
import { Transport } from "./Transport";

/** What to say when a song has no lanes to show. */
function Message({ song }: { song: Song }) {
  const stopped = song.phase === "failed" || song.phase === "cancelled";
  if (!stopped) return <div className="text-[15px]"><Status song={song} /></div>;
  const failed = song.phase === "failed";
  return (
    <div className="flex max-w-md flex-col items-center gap-2 rounded-2xl border bg-popover px-8 py-7 text-center shadow-2xl" role={failed ? "alert" : undefined}>
      <h3 className="font-display text-[23px] font-semibold tracking-[-0.02em]">{t(`phase.${song.phase}`)}</h3>
      <p className="leading-relaxed text-muted-foreground">
        {failed && song.failure ? failureText(song.failure) : t("phase.cancelledHint")}
        {failed ? ` ${t("phase.failedHint")}` : null}
      </p>
      <Button className="mt-3" onClick={() => retry([song.id])}>
        <RotateCw /> {failed ? t("list.retry") : t("list.again")}
      </Button>
    </div>
  );
}

/** Where things are in the stage, in pixels. */
function useGeometry() {
  const stage = useRef<HTMLDivElement>(null);
  const lanes = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ height: 700, top: 0, tall: 0 });
  useEffect(() => {
    const measure = () => {
      const outer = stage.current?.getBoundingClientRect();
      const inner = lanes.current?.getBoundingClientRect();
      if (!outer) return;
      const next = { height: outer.height, top: inner ? inner.top - outer.top : 0, tall: inner?.height ?? 0 };
      setSize((now) => (now.height === next.height && now.top === next.top && now.tall === next.tall ? now : next));
    };
    measure();
    const observer = new ResizeObserver(measure);
    if (stage.current) observer.observe(stage.current);
    if (lanes.current) observer.observe(lanes.current);
    return () => observer.disconnect();
  });
  return { stage, lanes, ...size };
}

/** True for a moment after the work ends, while the last strands settle. */
function useSettling(done: boolean, id: string | null) {
  const [settled, setSettled] = useState<string | null>(done ? id : null);
  useEffect(() => {
    if (!done) return setSettled(null);
    const timer = setTimeout(() => setSettled(id), 2200);
    return () => clearTimeout(timer);
  }, [done, id]);
  return done && settled !== id;
}

export function Stage({ dragging }: { dragging: boolean }) {
  const song = useSelected();
  const model = useSongs((s) => s.model);
  const layout = useSettings((s) => s.layout);
  const theme = useSettings((s) => s.theme);
  const view = useTimeline((s) => s.view);
  const loaded = usePlayer((s) => s.song);
  const still = useReducedMotion() ?? false;
  const { stage, lanes: laneBox, height, top, tall } = useGeometry();

  const needsModel = model !== null && !model.installed && song?.phase === "waiting";
  const running = song !== null && isRunning(song);
  const showLanes = song !== null && song.waves !== null && loaded === song.id && (running || song.phase === "done");
  // A song that was already finished when it was picked has nothing to unravel.
  const seen = useRef<string | null>(null);
  if (running) seen.current = song.id;
  const settling = useSettling(song?.phase === "done", song?.id ?? null) && seen.current === song?.id;
  const cord = !showLanes || running || settling;

  const lanes = LANES[layout];
  const laneTall = (tall - RULER) / lanes.length;
  const laneOf = SOURCES.map((source) => lanes.findIndex((lane) => lane.sources.includes(source)));
  const center = showLanes && tall > 0 ? top + RULER + (tall - RULER) / 2 : height * (song ? 0.5 : 0.3);
  const targets = laneOf.map((lane, i) =>
    showLanes && tall > 0 ? top + RULER + (lane + 0.5) * laneTall : center + (i - 2.5) * height * 0.075,
  );
  const place = (seconds: number) => (seconds - view.start) / view.span;
  // Past the edge at the end, so that the last strands come free as well.
  const front = !showLanes ? 0 : settling ? 1.4 : Math.min(1.4, Math.max(0, place(song.until)));
  const quickOpen = showLanes && running && song.quick?.ready ? song.quick : null;

  const onFrame = (at: number, opening: number[]) => {
    const { style } = laneBox.current ?? {};
    style?.setProperty("--front", String(at));
    style?.setProperty("--from", String(opening[0]));
    style?.setProperty("--to", String(opening[1]));
    style?.setProperty("--open", String(opening[2]));
  };

  return (
    <div className="relative flex min-w-0 flex-1 flex-col overflow-hidden" ref={stage}>
      {song && !needsModel ? <Header song={song} /> : null}
      {showLanes ? (
        <motion.div
          animate={{ opacity: 1 }}
          className={`flex min-h-0 flex-1 flex-col border-t ${cord && !still ? "unravelling" : ""}`}
          initial={{ opacity: 0 }}
          key={song.id}
          transition={panel}
        >
          <Transport />
          <Overview song={song} />
          <Lanes box={laneBox} song={song} />
        </motion.div>
      ) : null}
      <AnimatePresence>
        {cord ? (
          <motion.div
            animate={{ opacity: still && showLanes ? Math.max(0, 0.7 - song.progress) : 1 }}
            className="pointer-events-none absolute inset-y-0 right-0"
            exit={{ opacity: 0 }}
            initial={{ opacity: 0 }}
            key="cord"
            style={{ left: showLanes ? CONTROLS : 0 }}
            transition={panel}
          >
            <Unravel
              center={center}
              className="absolute inset-0"
              colors={laneOf.map((lane) => threadColor(lanes[lane]?.id ?? "other"))}
              front={still ? 0 : front}
              onFrame={onFrame}
              opening={quickOpen ? [place(quickOpen.start), place(quickOpen.end), 1] : undefined}
              plain="var(--instrumental)"
              radius={song ? 24 : Math.min(38, height * 0.05)}
              slack={dragging ? 1 : song && !running && !settling ? 0.6 : 0}
              still={still}
              tail={song ? (showLanes ? 0 : 0.35) : dragging ? 1 : 0.8}
              targets={targets}
              theme={theme}
              vanish={showLanes}
            />
          </motion.div>
        ) : null}
      </AnimatePresence>
      {song ? null : <Empty dragging={dragging} />}
      {song && !showLanes ? (
        <motion.div
          animate={{ opacity: 1 }}
          className={`absolute inset-x-0 bottom-0 z-10 grid justify-items-center overflow-auto p-6 ${needsModel ? "top-0 place-items-center" : running || song.phase === "waiting" ? "top-[62%]" : "top-[72px] place-items-center"}`}
          initial={{ opacity: 0 }}
          key={`${song.id} ${song.phase}`}
          transition={quick}
        >
          {needsModel ? <ModelCard /> : <Message song={song} />}
        </motion.div>
      ) : null}
      <AnimatePresence>
        {dragging && song ? (
          <motion.div
            animate={{ opacity: 1 }}
            className="absolute inset-0 z-30 grid place-items-center bg-background/92"
            exit={{ opacity: 0 }}
            initial={{ opacity: 0 }}
            transition={quick}
          >
            <div className="absolute inset-5 rounded-2xl border border-dashed border-foreground" />
            <p className="font-display text-5xl font-bold tracking-[-0.035em]">{t("empty.dragging")}</p>
          </motion.div>
        ) : null}
      </AnimatePresence>
    </div>
  );
}
