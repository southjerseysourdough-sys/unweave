import { Popover } from "@base-ui/react/popover";
import { ChevronDown, Download, FolderOpen, GripVertical, Loader2, MicOff } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import type { Format } from "@/lib/backend";
import { fileName, formatTime, rateName } from "@/lib/display";
import { t } from "@/lib/i18n";
import { saveFolder, useSettings } from "@/lib/settings";
import { cancelSong, isRunning, save, show, type Song, useSongs } from "@/lib/songs";
import { COUNTS, LANES, type Layout } from "@/lib/stems";
import { cn } from "@/lib/utils";
import { useDragOut } from "./dragOut";
import { Status } from "./Status";

const FORMATS: Format[] = ["wav16", "wav24", "wav32", "flac"];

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

function SaveMenu({ song }: { song: Song }) {
  const { format, exactSum, layout, change } = useSettings();
  const ready = song.phase === "done" && !song.saving;
  const catcher = LANES[layout].at(-1)?.id ?? "other";
  return (
    <Popover.Root>
      <Popover.Trigger
        render={<Button aria-label={t("format.label")} className="w-8 rounded-l-none border-l-black/50 px-0" />}
      >
        <ChevronDown />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="end" className="isolate z-40" sideOffset={8}>
          <Popover.Popup className="flex w-80 origin-(--transform-origin) flex-col gap-4 rounded-xl border bg-popover p-4 shadow-xl outline-none data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0">
            <div className="flex items-center justify-between gap-3">
              <span>{t("format.label")}</span>
              <Select onValueChange={(v) => change({ format: v as Format })} value={format}>
                <SelectTrigger aria-label={t("format.label")} className="w-44">
                  <SelectValue>{t(`format.${format}`)}</SelectValue>
                </SelectTrigger>
                <SelectContent>
                  {FORMATS.map((id) => (
                    <SelectItem key={id} value={id}>
                      {t(`format.${id}`)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <label className="flex items-start justify-between gap-4" htmlFor="exact">
              <span>
                {t("exact.label")}
                <span className="mt-0.5 block text-xs leading-snug text-muted-foreground">
                  {t("exact.hint", { stem: t(`stem.${catcher}`) })}
                </span>
              </span>
              <Switch checked={exactSum} id="exact" onCheckedChange={(on) => change({ exactSum: on })} />
            </label>
            <div className="-mx-4 h-px bg-border" />
            <Button
              className="h-auto justify-start gap-3 rounded-lg px-3 py-2 text-left whitespace-normal"
              disabled={!ready}
              onClick={() => void save(song.id, { layout: "karaoke" })}
              variant="outline"
            >
              <MicOff />
              <span>
                {t("save.karaoke")}
                <span className="block text-xs font-normal text-muted-foreground">{t("save.karaokeHint")}</span>
              </span>
            </Button>
            <Button
              className="h-auto justify-start gap-3 rounded-lg px-3 py-2 text-left"
              disabled={!song.saved}
              onClick={() => void show(song.saved?.files[0]?.path ?? saveFolder())}
              variant="outline"
            >
              <FolderOpen />
              <span className="min-w-0">
                {t("list.show")}
                <span className="block truncate text-xs font-normal text-muted-foreground">
                  {fileName(song.saved?.folder ?? saveFolder())}
                </span>
              </span>
            </Button>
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
                  disabled={!ready}
                  onPointerDown={drag.onPointerDown}
                  variant="outline"
                />
              }
            >
              {drag.preparing ? <Loader2 className="animate-spin" /> : <GripVertical />}
              {t("drag.all")}
            </TooltipTrigger>
            <TooltipContent side="bottom">{t("drag.allHint")}</TooltipContent>
          </Tooltip>
          <div className="flex shrink-0">
            <Button
              className="rounded-r-none pl-3!"
              disabled={!ready || song.saving}
              onClick={() => void save(song.id)}
            >
              {song.saving ? <Loader2 className="animate-spin" /> : <Download />}
              {song.saving ? t("save.saving") : t("save.stems")}
            </Button>
            <SaveMenu song={song} />
          </div>
        </>
      ) : null}
    </header>
  );
}
