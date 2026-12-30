// The list of songs. Its keys and row actions come from Unreel's queue.
import { FolderOpen, Plus, RotateCw, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import type { KeyboardEvent } from "react";
import { BorderBeam } from "@/components/ui/border-beam";
import { Button } from "@/components/ui/button";
import { ScrollArea } from "@/components/ui/scroll-area";
import { formatTime } from "@/lib/display";
import { t } from "@/lib/i18n";
import {
  firstOf,
  cancelSong,
  clearFinished,
  isBusy,
  isRunning,
  removeSongs,
  retry,
  select,
  show,
  type Song,
  useSongs,
} from "@/lib/songs";
import { cn } from "@/lib/utils";
import { IconButton } from "./IconButton";
import { quick } from "./motion";
import { MOD, pickSongs } from "./picking";
import { Status } from "./Status";

function onListKey(event: KeyboardEvent<HTMLUListElement>) {
  const row = (event.target as HTMLElement).closest<HTMLElement>("[data-row]");
  if (!row) return;
  const rows = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-row]")];
  const at = rows.indexOf(row);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1 }[event.key];
  if (to !== undefined) {
    event.preventDefault();
    rows[Math.min(rows.length - 1, Math.max(0, to))]?.focus();
  } else if ((event.key === "Delete" || event.key === "Backspace") && row.dataset.row) {
    event.preventDefault();
    (rows[at + 1] ?? rows[at - 1])?.focus();
    removeSongs([row.dataset.row]);
  }
}

function Row({ song, selected }: { song: Song; selected: boolean }) {
  const running = isRunning(song);
  const again = song.phase === "failed" || song.phase === "cancelled";
  return (
    <motion.li
      animate={{ opacity: 1, height: "auto" }}
      className="group relative overflow-hidden rounded-lg"
      exit={{ opacity: 0, height: 0 }}
      initial={{ opacity: 0, height: 0 }}
      transition={quick}
    >
      <button
        aria-current={selected || undefined}
        className={cn(
          "flex w-full flex-col gap-1 rounded-lg px-3 py-2.5 text-left focus-mark transition-colors",
          selected ? "bg-secondary" : "hover:bg-muted",
        )}
        data-row={song.id}
        onClick={() => select(song.id)}
        type="button"
      >
        <span className="w-full truncate font-medium group-focus-within:pr-14 group-hover:pr-14" title={song.name}>
          {song.name}
        </span>
        <span className="flex w-full items-center justify-between gap-2 text-xs">
          <Status song={song} />
          <span className="font-mono text-[11px] text-muted-foreground">
            {song.duration ? formatTime(song.duration, 0) : ""}
          </span>
        </span>
      </button>
      {running ? <BorderBeam duration={5} size={70} /> : null}
      <div className="absolute top-1.5 right-1.5 flex opacity-0 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
        {song.saved ? (
          <IconButton
            label={t("list.show")}
            onClick={() => song.saved && void show(firstOf(song.saved))}
            size="icon-xs"
          >
            <FolderOpen />
          </IconButton>
        ) : null}
        {again ? (
          <IconButton label={t("list.retry")} onClick={() => retry([song.id])} size="icon-xs">
            <RotateCw />
          </IconButton>
        ) : null}
        <IconButton
          label={isBusy(song) ? t("action.cancel") : t("list.remove")}
          onClick={() => (isBusy(song) ? cancelSong(song.id) : removeSongs([song.id]))}
          size="icon-xs"
        >
          <X />
        </IconButton>
      </div>
    </motion.li>
  );
}

export function Sidebar() {
  const songs = useSongs((s) => s.songs);
  const selected = useSongs((s) => s.selected);
  const stuck = songs.filter((song) => song.phase === "failed" || song.phase === "cancelled");
  const done = songs.filter((song) => song.phase === "done").length;
  return (
    <aside className="flex h-full w-[248px] shrink-0 flex-col border-r bg-card">
      <div className="flex h-12 items-center justify-between pr-2.5 pl-4">
        <h2 className="text-[13px] font-medium text-muted-foreground">{t("list.songs", { count: songs.length })}</h2>
        <IconButton keys={`${MOD}O`} label={t("add.songs")} onClick={() => void pickSongs()}>
          <Plus />
        </IconButton>
      </div>
      <ScrollArea className="min-h-0 flex-1">
        <ul className="flex flex-col gap-0.5 px-2 pb-3" onKeyDown={onListKey}>
          <AnimatePresence initial={false}>
            {songs.map((song) => (
              <Row key={song.id} selected={song.id === selected} song={song} />
            ))}
          </AnimatePresence>
        </ul>
      </ScrollArea>
      {stuck.length > 0 || done > 1 ? (
        <div className="flex gap-1 border-t p-2">
          {stuck.length > 0 ? (
            <Button onClick={() => retry(stuck.map((song) => song.id))} size="sm" variant="ghost">
              {t("list.retryAll", { count: stuck.length })}
            </Button>
          ) : null}
          {done > 1 ? (
            <Button className="ml-auto" onClick={clearFinished} size="sm" variant="ghost">
              {t("list.clear")}
            </Button>
          ) : null}
        </div>
      ) : null}
    </aside>
  );
}
