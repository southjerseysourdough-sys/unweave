import { Popover } from "@base-ui/react/popover";
import { ChevronDown, Download, FolderOpen, GripVertical, Loader2, MicOff, SlidersHorizontal, X } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import type { Format, Midi } from "@/lib/backend";
import { fileName, formatTime, lengthText, rateName } from "@/lib/display";
import { t } from "@/lib/i18n";
import { saveFolder, useSettings } from "@/lib/settings";
import { bpmText } from "@/lib/music";
import { clearLoop, usePlayer } from "@/lib/player";
import {
  activeLoop,
  cancelSong,
  choose,
  chosen,
  firstOf,
  isRunning,
  saveKaraoke,
  saveMix,
  saveStems,
  show,
  type Song,
  useSongs,
} from "@/lib/songs";
import { COUNTS, LANES, type Layout, threadColor } from "@/lib/stems";
import { cn } from "@/lib/utils";
import { useDragOut } from "./dragOut";
import { keyText } from "./Speed";
import { Status } from "./Status";
import { StemIcon } from "./StemIcon";

const FORMATS: Format[] = ["wav16", "wav24", "wav32", "flac"];
const MIDI: Midi[] = ["no", "also", "only"];

function Layouts() {
  const layout = useSettings((s) => s.layout);
  const change = useSettings((s) => s.change);
  return (
    <fieldset className="flex shrink-0 items-center gap-2">
      <legend className="sr-only">{t("layout.label")}</legend>
      <div className="flex rounded-full border bg-track p-0.5">
        {(Object.keys(COUNTS) as Layout[]).map((id) => (
          <label
            className={cn(
              "relative grid h-7 w-9 cursor-default place-items-center rounded-full font-mono text-[13px] transition-colors has-focus-visible:outline-2 has-focus-visible:outline-ring",
              layout === id ? "bg-secondary text-foreground" : "text-muted-foreground hover:text-foreground",
            )}
            key={id}
            title={t("layout.count", { count: COUNTS[id] })}
          >
            <input
              aria-label={t("layout.count", { count: COUNTS[id] })}
              checked={layout === id}
              className="absolute inset-0 opacity-0"
              name="layout"
              onChange={() => change({ layout: id })}
              type="radio"
            />
            {COUNTS[id]}
          </label>
        ))}
      </div>
      <span aria-hidden className="text-xs text-muted-foreground max-[1100px]:hidden">
        {t("layout.label").toLowerCase()}
      </span>
    </fieldset>
  );
}

function Choice<T extends string>({
  label,
  value,
  options,
  name,
  onChange,
}: {
  label: string;
  value: T;
  options: T[];
  name: (id: T) => string;
  onChange: (id: T) => void;
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <span>{label}</span>
      <Select onValueChange={(v) => onChange(v as T)} value={value}>
        <SelectTrigger aria-label={label} className="w-48">
          <SelectValue>{name(value)}</SelectValue>
        </SelectTrigger>
        <SelectContent>
          {options.map((id) => (
            <SelectItem key={id} value={id}>
              {name(id)}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

function Toggle(props: { id: string; label: string; hint: string; on: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="flex items-start justify-between gap-4" htmlFor={props.id}>
      <span>
        {props.label}
        <span className="mt-0.5 block text-xs leading-snug text-muted-foreground">{props.hint}</span>
      </span>
      <Switch checked={props.on} id={props.id} onCheckedChange={props.onChange} />
    </label>
  );
}

function Action(props: { icon: ReactNode; label: string; hint: string; disabled: boolean; onClick: () => void }) {
  return (
    <Button
      className="h-auto justify-start gap-3 rounded-lg px-3 py-2 text-left whitespace-normal"
      disabled={props.disabled}
      onClick={props.onClick}
      variant="outline"
    >
      {props.icon}
      <span className="min-w-0">
        {props.label}
        <span className="block truncate text-xs font-normal text-muted-foreground">{props.hint}</span>
      </span>
    </Button>
  );
}

/** The full song, or only the loop when there is one. It's the full song until someone says so. */
function Parts({ song }: { song: Song }) {
  const loop = usePlayer(activeLoop);
  const onlyLoop = useSongs((s) => s.onlyLoop);
  const parts = [
    { only: false, name: t("save.fullSong", { length: formatTime(song.duration ?? 0, 0) }) },
    ...(loop
      ? [
          {
            only: true,
            name: t("save.onlyLoop", {
              start: formatTime(loop.start),
              end: formatTime(loop.end),
              length: lengthText(loop.end - loop.start),
            }),
          },
        ]
      : []),
  ];
  return (
    <div aria-label={t("save.part")} role="radiogroup">
      <div className="mb-2 flex items-center justify-between">
        <span>{t("save.part")}</span>
        {loop ? (
          <Button className="-my-1" onClick={clearLoop} size="xs" variant="outline">
            <X /> {t("player.clearLoop")}
          </Button>
        ) : null}
      </div>
      <div className="flex flex-col gap-1.5">
        {parts.map(({ only, name }) => (
          <label
            className={cn(
              "relative flex h-8 items-center gap-2.5 rounded-full border px-3 text-[13px] tabular-nums transition-colors has-focus-visible:outline-2 has-focus-visible:outline-ring",
              onlyLoop === only ? "border-input bg-secondary" : "text-muted-foreground hover:text-foreground",
            )}
            key={name}
          >
            <input
              checked={onlyLoop === only}
              className="absolute inset-0 opacity-0"
              name="part"
              onChange={() => useSongs.setState({ onlyLoop: only })}
              type="radio"
            />
            <span
              aria-hidden
              className={cn(
                "size-3 shrink-0 rounded-full border border-input",
                onlyLoop === only && "border-[3.5px] border-foreground",
              )}
            />
            {name}
          </label>
        ))}
      </div>
    </div>
  );
}

function SaveMenu({ song }: { song: Song }) {
  const { format, exactSum, layout, midi, zip, change } = useSettings();
  const onlyLoop = useSongs((s) => s.onlyLoop);
  const skipped = useSongs((s) => s.skipped);
  const ready = song.phase === "done" && !song.saving;
  const catcher = LANES[layout].at(-1)?.id ?? "other";
  const picked = chosen(skipped);
  return (
    <Popover.Root>
      <Popover.Trigger
        render={<Button aria-label={t("save.options")} className="w-8 rounded-l-none border-l-black/50 px-0" />}
      >
        <ChevronDown />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          align="end"
          className="isolate z-40"
          // Under the button, and scrolling if it has to, so that it never covers the button.
          collisionAvoidance={{ side: "none", fallbackAxisSide: "none" }}
          sideOffset={8}
        >
          <Popover.Popup className="flex max-h-(--available-height) w-[23rem] origin-(--transform-origin) flex-col gap-3.5 overflow-y-auto rounded-xl border bg-popover p-4 shadow-xl outline-none data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0">
            <Parts song={song} />
            <fieldset>
              <legend className="mb-2">{t("save.which")}</legend>
              <div className="grid grid-cols-3 gap-1.5">
                {LANES[layout].map(({ id }) => {
                  const on = picked.includes(id);
                  return (
                    <label
                      className={cn(
                        "relative flex h-8 items-center gap-2 rounded-full border px-3 text-[13px] transition-colors has-focus-visible:outline-2 has-focus-visible:outline-ring",
                        on ? "border-input bg-secondary" : "border-dashed text-muted-foreground hover:text-foreground",
                      )}
                      key={id}
                    >
                      <input
                        checked={on}
                        className="absolute inset-0 opacity-0"
                        onChange={(event) => choose(id, event.target.checked)}
                        type="checkbox"
                      />
                      <StemIcon
                        className="size-3.5 shrink-0"
                        id={id}
                        style={{ color: on ? threadColor(id) : "currentColor" }}
                      />
                      <span className="truncate">{t(`stem.${id}`)}</span>
                    </label>
                  );
                })}
              </div>
            </fieldset>
            <Choice
              label={t("format.label")}
              name={(id) => t(`format.${id}`)}
              onChange={(id) => change({ format: id })}
              options={FORMATS}
              value={format}
            />
            <Choice
              label={t("midi.label")}
              name={(id) => t(`midi.${id}`)}
              onChange={(id) => change({ midi: id })}
              options={MIDI}
              value={midi}
            />
            {midi === "no" ? null : (
              <p className="-mt-2 text-xs leading-snug text-muted-foreground">{t("midi.hint")}</p>
            )}
            <Toggle
              hint={t("zip.hint")}
              id="zip"
              label={t("zip.label")}
              on={zip}
              onChange={(on) => change({ zip: on })}
            />
            <Toggle
              hint={t("exact.hint", { stem: t(`stem.${catcher}`) })}
              id="exact"
              label={t("exact.label")}
              on={exactSum}
              onChange={(on) => change({ exactSum: on })}
            />
            <div className="-mx-4 h-px shrink-0 bg-border" />
            <div className="flex flex-col gap-2">
              <Action
                disabled={!ready}
                hint={onlyLoop ? t("save.mixLoop") : t("save.mixHint")}
                icon={<SlidersHorizontal />}
                label={t("save.mix")}
                onClick={() => saveMix(song.id)}
              />
              <Action
                disabled={!ready}
                hint={t(onlyLoop ? "save.karaokeLoop" : "save.karaokeHint")}
                icon={<MicOff />}
                label={t("save.karaoke")}
                onClick={() => saveKaraoke(song.id)}
              />
              <Action
                disabled={!song.saved}
                hint={fileName(song.saved?.folder ?? saveFolder())}
                icon={<FolderOpen />}
                label={t("list.show")}
                onClick={() => song.saved && void show(firstOf(song.saved))}
              />
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function Header({ song }: { song: Song }) {
  const running = useSongs((s) => s.running);
  const drag = useDragOut(song.id, null);
  const ready = song.phase === "done";
  const skipped = useSongs((s) => s.skipped);
  const layout = useSettings((s) => s.layout);
  const onlyLoop = useSongs((s) => s.onlyLoop);
  const count = chosen(skipped).length;
  const { bpm = null } = song.music ?? {};
  const heard = [bpm ? t("music.bpm", { bpm: bpmText(bpm) }) : null, keyText(song.music)].filter(Boolean).join(" · ");
  return (
    <header className="flex h-[72px] shrink-0 items-center gap-3 pr-4 pl-5">
      <div className="mr-auto min-w-0">
        <h2 className="truncate font-display text-[21px] leading-7 font-semibold tracking-[-0.015em]" title={song.path}>
          {song.name}
        </h2>
        <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
          <Status song={song} />
          {song.duration && !isRunning(song) ? (
            <span className="truncate font-mono text-xs max-[1100px]:hidden">
              {formatTime(song.duration, 0)}
              {song.sampleRate ? ` · ${rateName(song.sampleRate)}` : ""}
            </span>
          ) : null}
          {heard ? <span className="ml-1 shrink-0 font-mono text-xs text-foreground">{heard}</span> : null}
          {song.note ? <span className="truncate text-xs text-warning">{song.note}</span> : null}
          {running?.fallback && isRunning(song) ? <span className="sr-only">{t("device.fell")}</span> : null}
        </div>
      </div>
      {ready || isRunning(song) ? <Layouts /> : null}
      {isRunning(song) ? (
        <Button onClick={() => cancelSong(song.id)} variant="outline">
          {t("action.cancel")}
        </Button>
      ) : ready ? (
        <>
          <Tooltip>
            <TooltipTrigger
              render={
                <Button
                  className={cn("gap-1.5 pl-2.5!", ready && "cursor-grab active:cursor-grabbing")}
                  disabled={!ready || count === 0}
                  onPointerDown={drag.onPointerDown}
                  variant="outline"
                />
              }
            >
              {drag.preparing ? <Loader2 className="animate-spin" /> : <GripVertical />}
              {count === LANES[layout].length ? t("drag.all") : t("drag.some", { count })}
            </TooltipTrigger>
            <TooltipContent side="bottom">{t("drag.allHint")}</TooltipContent>
          </Tooltip>
          <div className="flex shrink-0">
            <Button
              className="rounded-r-none pl-3!"
              disabled={!ready || song.saving || count === 0}
              onClick={() => saveStems(song.id)}
            >
              {song.saving ? <Loader2 className="animate-spin" /> : <Download />}
              {song.saving
                ? t("save.saving")
                : onlyLoop
                  ? t("save.loop")
                  : count === LANES[layout].length
                  ? t("save.stems")
                  : t("save.some", { count })}
            </Button>
            <SaveMenu song={song} />
          </div>
        </>
      ) : null}
    </header>
  );
}
