import { MotionConfig } from "motion/react";
import { useEffect, useState } from "react";
import { About } from "@/app/About";
import { BriefLoop, Clipping, QuitPrompt, Settings, Shortcuts } from "@/app/Dialogs";
import { dragOut } from "@/app/dragOut";
import { pickSongFolder, pickSongs } from "@/app/picking";
import { Sidebar } from "@/app/Sidebar";
import { Stage } from "@/app/Stage";
import { type Panel, TopBar } from "@/app/TopBar";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { backend } from "@/lib/backend";
import { useLanguage } from "@/lib/i18n";
import { PLAIN } from "@/lib/music";
import * as player from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { addPaths, findModel, saveMix, saveStems, useSongs, warm } from "@/lib/songs";
import { LANES } from "@/lib/stems";
import { fitAll, zoom } from "@/lib/timeline";

/** Files dropped on the window, opened with the app, or sent by a second launch. */
function useIncomingFiles() {
  const [dragging, setDragging] = useState(false);
  useEffect(() => {
    const drop = backend.onDrop((event) => {
      if (event.type === "enter" && !dragOut.active) {
        setDragging(true);
        warm();
      } else {
        setDragging(false);
        if (event.type === "drop" && !dragOut.active) void addPaths(event.paths);
      }
    });
    const opened = backend.onFilesOpened((paths) => void addPaths(paths));
    void findModel().then(backend.takeOpenedPaths).then(addPaths);
    return () => {
      void drop.then((off) => off());
      void opened.then((off) => off());
    };
  }, []);
  return dragging;
}

function useShortcuts(onPanel: (panel: Panel) => void) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      // Dialogs, menus and open lists handle their own keys. Panels for playing along don't.
      if (event.defaultPrevented || target.closest("[role=dialog]:not([data-keys]),[role=menu],[role=listbox]")) return;
      const key = event.key.toLowerCase();
      const run = (action: () => void) => {
        event.preventDefault();
        if (!event.repeat) action();
      };
      if (event.ctrlKey || event.metaKey) {
        const { selected } = useSongs.getState();
        if (key === "o") run(() => void (event.shiftKey ? pickSongFolder() : pickSongs()));
        else if (key === "s" && selected) run(() => (event.shiftKey ? saveMix(selected) : saveStems(selected)));
        else if (key === ",") run(() => onPanel("settings"));
        return;
      }
      const onSlider = target.matches("input[type=range]");
      if (event.altKey || (target.closest("input,textarea,[role=combobox]") && !onSlider)) return;
      if (key === "?") return run(() => onPanel("keys"));
      if (!player.usePlayer.getState().song) return;
      const arrow = { arrowleft: -1, arrowright: 1 }[key];
      const digit = /^Digit([1-6])$/.exec(event.code)?.[1];
      if (arrow) {
        if (onSlider) return;
        event.preventDefault();
        void player.skip(arrow * (event.shiftKey ? 1 : 5));
      } else if (key === " " && (onSlider || target.matches("[data-row]") || !target.closest("button,summary,[role]"))) {
        run(() => void player.toggle());
      } else if (key === "home" && !onSlider) run(() => void player.seek(0));
      else if (digit) {
        // By place on the keyboard, because Shift turns digits into signs.
        const lane = LANES[useSettings.getState().layout][Number(digit) - 1];
        if (!lane) return;
        const { solo, mute } = player.controlOf(lane.id);
        run(() => player.control(lane.id, event.shiftKey ? { mute: !mute } : { solo: !solo }));
      } else if (key === "c") run(() => player.compare());
      else if (key === "l") run(player.toggleLoop);
      else if (key === "i") run(() => player.markLoop("start"));
      else if (key === "o") run(() => player.markLoop("end"));
      // By sign and by place, because many keyboards have no brackets of their own.
      else if (key === "[" || event.code === "BracketLeft") event.shiftKey ? player.higher(-1) : player.faster(-0.05);
      else if (key === "]" || event.code === "BracketRight") event.shiftKey ? player.higher(1) : player.faster(0.05);
      else if (key === "\\" || event.code === "Backslash") run(() => player.vary(PLAIN));
      else if (key === "+" || key === "=") zoom(1 / 1.6);
      else if (key === "-") zoom(1.6);
      else if (key === "0") run(fitAll);
    };
    // A row is a button, which would also click when Space is let go.
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === " " && (event.target as HTMLElement).matches("[data-row]")) event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [onPanel]);
}

export default function App() {
  const empty = useSongs((s) => s.songs.length === 0);
  const [panel, setPanel] = useState<Panel | null>(null);
  const language = useLanguage();
  const dragging = useIncomingFiles();
  useShortcuts(setPanel);
  const opens = (name: Panel) => ({
    open: panel === name,
    onOpenChange: (open: boolean) => setPanel(open ? name : null),
  });
  return (
    <MotionConfig reducedMotion="user">
      <TooltipProvider delay={450}>
        <div className="flex h-full flex-col" key={language}>
          <TopBar empty={empty} onPanel={setPanel} />
          <main className="flex min-h-0 flex-1">
            {empty ? null : <Sidebar />}
            <Stage dragging={dragging} />
          </main>
        </div>
        <Settings {...opens("settings")} />
        <Shortcuts {...opens("keys")} />
        <About {...opens("about")} />
        <Clipping />
        <BriefLoop />
        <QuitPrompt />
        <Toaster offset={{ bottom: 16, right: 16 }} position="bottom-right" />
      </TooltipProvider>
    </MotionConfig>
  );
}
