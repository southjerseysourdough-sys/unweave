// Settings, keyboard shortcuts, and the questions the app asks.
import { FolderOpen, Trash2 } from "lucide-react";
import { type ReactNode, useEffect, useId, useState } from "react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { backend, type DeviceChoice } from "@/lib/backend";
import { formatTime, lengthText, roundUp } from "@/lib/display";
import { languages, t } from "@/lib/i18n";
import { saveFolder, THEMES, useSettings } from "@/lib/settings";
import { find, isBusy, isRunning, modelSize, removeModel, save, useSongs } from "@/lib/songs";
import { SOURCES, threadColor } from "@/lib/stems";
import { cn } from "@/lib/utils";
import { Keys } from "./IconButton";
import { MOD, pickSaveFolder } from "./picking";

type Props = { open: boolean; onOpenChange: (open: boolean) => void };

function Setting({ label, hint, children }: { label: string; hint?: ReactNode; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="flex items-center justify-between gap-6 border-b py-3.5 last:border-b-0">
      <label className="min-w-0" htmlFor={id}>
        {label}
        {hint ? <span className="mt-0.5 block text-xs leading-snug text-muted-foreground">{hint}</span> : null}
      </label>
      {children(id)}
    </div>
  );
}

/** Each choice wears its own theme, so what it shows is what the window will look like. */
function ThemePicker() {
  const theme = useSettings((s) => s.theme);
  const change = useSettings((s) => s.change);
  return (
    <fieldset className="border-b pb-4">
      <legend className="pb-2.5">{t("settings.theme")}</legend>
      <div className="grid grid-cols-3 gap-2.5">
        {THEMES.map((name) => (
          <label className="group relative block" key={name}>
            <input
              checked={theme === name}
              className="peer absolute inset-0 opacity-0"
              name="theme"
              onChange={() => change({ theme: name })}
              type="radio"
              value={name}
            />
            {/* The focus outline is out here, in the window's own colors. */}
            <span aria-hidden className="block rounded-lg outline-offset-2 outline-ring peer-focus-visible:outline-2">
              <span className="block overflow-hidden rounded-lg border bg-background" data-theme={name}>
                <span className="flex h-4 items-center justify-between plate border-b px-1.5">
                  <span className="h-1 w-6 rounded-full bg-foreground" />
                  <span className="h-2 w-4 rounded-full metal" />
                </span>
                <span className="flex flex-col gap-[3px] px-1.5 py-2">
                  {SOURCES.map((id, i) => (
                    <span
                      className="h-[3px] rounded-full"
                      key={id}
                      style={{ background: threadColor(id), width: `${[82, 64, 94, 56, 74, 88][i]}%` }}
                    />
                  ))}
                </span>
              </span>
            </span>
            <span className="mt-1.5 flex items-center gap-1.5 text-xs text-muted-foreground group-hover:text-foreground peer-checked:text-foreground">
              <span
                aria-hidden
                className={cn("size-3 rounded-full border border-input", theme === name && "border-[3.5px] border-foreground")}
              />
              {t(`theme.${name}`)}
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function Settings({ open, onOpenChange }: Props) {
  const { device, autoSave, autoPlay, language, change } = useSettings();
  const model = useSongs((s) => s.model);
  const busy = useSongs((s) => s.songs.some(isRunning));
  const devices: DeviceChoice[] = ["auto", "gpu", "cpu"];
  const names = new Map([["auto", t("settings.languageAuto")], ...languages.map((l) => [l.code, l.name] as const)]);
  return (
    <Dialog onOpenChange={onOpenChange} open={open}>
      <DialogContent className="max-h-[calc(100%-2rem)] gap-2 overflow-y-auto p-6 [scrollbar-color:var(--border)_transparent] [scrollbar-width:thin] sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="font-display text-2xl font-semibold tracking-[-0.02em]">{t("settings.title")}</DialogTitle>
          <DialogDescription className="sr-only">{t("settings.title")}</DialogDescription>
        </DialogHeader>
        <div>
          <ThemePicker />
          <Setting hint={t("settings.deviceHint")} label={t("settings.device")}>
            {(id) => (
              <Select onValueChange={(v) => change({ device: v as DeviceChoice })} value={device}>
                <SelectTrigger className="w-56 shrink-0" id={id}>
                  <SelectValue>{t(`settings.${device}`)}</SelectValue>
                </SelectTrigger>
                <SelectContent>
                  {devices.map((choice) => (
                    <SelectItem key={choice} value={choice}>
                      {t(`settings.${choice}`)}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
          </Setting>
          <Setting label={t("settings.autoPlay")}>
            {(id) => <Switch checked={autoPlay} id={id} onCheckedChange={(on) => change({ autoPlay: on })} />}
          </Setting>
          <Setting hint={t("settings.autoSaveHint")} label={t("settings.autoSave")}>
            {(id) => <Switch checked={autoSave} id={id} onCheckedChange={(on) => change({ autoSave: on })} />}
          </Setting>
          <Setting hint={<span className="block truncate font-mono text-[11px]">{saveFolder()}</span>} label={t("settings.folder")}>
            {(id) => (
              <Button className="shrink-0" id={id} onClick={() => void pickSaveFolder()} variant="outline">
                <FolderOpen /> {t("settings.change")}
              </Button>
            )}
          </Setting>
          {languages.length > 1 ? (
            <Setting label={t("settings.language")}>
              {(id) => (
                <Select onValueChange={(v) => change({ language: String(v) })} value={language}>
                  <SelectTrigger className="w-56 shrink-0" id={id}>
                    <SelectValue>{names.get(language) ?? language}</SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    {[...names].map(([code, name]) => (
                      <SelectItem key={code} value={code}>
                        {name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            </Setting>
          ) : null}
          <Setting
            hint={
              model?.builtIn
                ? t("settings.modelBuiltIn", { size: modelSize(model) })
                : model?.installed
                  ? t("settings.modelReady", { size: modelSize(model) })
                  : t("settings.modelMissing")
            }
            label={t("settings.model")}
          >
            {(id) =>
              model?.installed && !model.builtIn ? (
                <Button className="shrink-0" disabled={busy} id={id} onClick={() => void removeModel()} variant="outline">
                  <Trash2 /> {t("settings.modelRemove")}
                </Button>
              ) : null
            }
          </Setting>
        </div>
      </DialogContent>
    </Dialog>
  );
}

const SHORTCUTS: [string, string[]][] = [
  ["keys.play", ["Space"]],
  ["keys.compare", ["C"]],
  ["keys.solo", ["1–6"]],
  ["keys.muteStem", ["Shift+1–6"]],
  ["keys.skip", ["←", "→"]],
  ["keys.loop", ["L"]],
  ["keys.loopEdges", ["I", "O"]],
  ["keys.speed", ["[", "]"]],
  ["keys.pitch", ["Shift+[", "Shift+]"]],
  ["keys.plain", ["\\"]],
  ["keys.zoom", ["+", "−", "0"]],
  ["keys.add", [`${MOD}O`]],
  ["keys.save", [`${MOD}S`]],
  ["keys.saveMix", [`${MOD}Shift+S`]],
];

export function Shortcuts({ open, onOpenChange }: Props) {
  return (
    <Dialog onOpenChange={onOpenChange} open={open}>
      <DialogContent className="p-6">
        <DialogHeader>
          <DialogTitle className="font-display text-2xl font-semibold tracking-[-0.02em]">{t("keys.title")}</DialogTitle>
          <DialogDescription className="sr-only">{t("keys.title")}</DialogDescription>
        </DialogHeader>
        <dl>
          {SHORTCUTS.map(([label, keys]) => (
            <div className="flex items-center justify-between border-b py-2 last:border-b-0" key={label}>
              <dt>{t(label)}</dt>
              <dd className="flex gap-1">
                {keys.map((key) => (
                  <Keys key={key}>{key}</Keys>
                ))}
              </dd>
            </div>
          ))}
        </dl>
      </DialogContent>
    </Dialog>
  );
}

/** Levels are never changed, and peaks never cut, without asking here first. */
export function Clipping() {
  const clipping = useSongs((s) => s.clipping);
  // Kept while the dialog fades out.
  const [shown, setShown] = useState(clipping);
  useEffect(() => {
    if (clipping) setShown(clipping);
  }, [clipping]);
  const close = () => useSongs.setState({ clipping: null });
  if (!shown) return null;
  const { id, options, clip } = shown;
  const over = roundUp(clip.overDb);
  const choices = [
    { name: "float", change: { format: "wav32" as const } },
    { name: "lower", change: { gainDb: options.gainDb - over } },
    { name: "cut", change: { allowClipping: true } },
  ];
  const values = { stem: clip.stem, format: t(`format.${options.format}`), over };
  return (
    <Dialog onOpenChange={(open) => !open && close()} open={clipping !== null}>
      <DialogContent className="p-6 sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="pr-6 font-display text-xl leading-6 font-semibold tracking-[-0.02em]">{t("clip.title", values)}</DialogTitle>
          <DialogDescription className="leading-relaxed">{t("clip.body", values)}</DialogDescription>
        </DialogHeader>
        <div className="flex flex-col gap-2">
          {choices.map(({ name, change }) => (
            <Button
              className="h-auto flex-col items-start gap-0.5 rounded-lg px-4 py-3 text-left whitespace-normal"
              key={name}
              onClick={() => {
                close();
                void save(id, { ...options, ...change, sure: true });
              }}
              variant="outline"
            >
              {t(name === "lower" && options.mix ? "clip.lowerMix" : `clip.${name}`, values)}
              <span className="text-xs font-normal text-muted-foreground">{t(name === "lower" && options.mix ? "clip.lowerMixHint" : `clip.${name}Hint`)}</span>
            </Button>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  );
}

/** A very short loop may be meant, such as one hit of a drum, or it may be a mistake. */
export function BriefLoop() {
  const brief = useSongs((s) => s.brief);
  // Kept while the dialog fades out.
  const [shown, setShown] = useState(brief);
  useEffect(() => {
    if (brief) setShown(brief);
  }, [brief]);
  const close = () => useSongs.setState({ brief: null });
  if (!shown?.options.range) return null;
  const { id, options } = shown;
  const [start, end] = shown.options.range;
  const values = {
    length: lengthText(end - start, 3),
    start: formatTime(start),
    end: formatTime(end),
    full: formatTime(find(id)?.duration ?? 0, 0),
  };
  const choices = [
    { name: "brief.loop", change: { sure: true } },
    { name: "brief.full", change: { range: null } },
  ] as const;
  return (
    <Dialog onOpenChange={(open) => !open && close()} open={brief !== null}>
      <DialogContent className="p-6 sm:max-w-md">
        <DialogHeader>
          <DialogTitle className="pr-6 font-display text-xl leading-6 font-semibold tracking-[-0.02em]">{t("brief.title", values)}</DialogTitle>
          <DialogDescription className="leading-relaxed">{t("brief.body", values)}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          {choices.map(({ name, change }) => (
            <Button
              key={name}
              onClick={() => {
                close();
                if (name === "brief.full") useSongs.setState({ onlyLoop: false });
                void save(id, { ...options, ...change });
              }}
              variant={name === "brief.full" ? "default" : "outline"}
            >
              {t(name, values)}
            </Button>
          ))}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Asks before closing the window while songs are still being separated. From Unreel. */
export function QuitPrompt() {
  const [open, setOpen] = useState(false);
  const left = useSongs((s) => s.songs.filter(isBusy).length);
  useEffect(() => {
    const stop = backend.onClose((stay) => {
      if (useSongs.getState().songs.some(isRunning)) {
        stay();
        setOpen(true);
      }
    });
    return () => void stop.then((off) => off());
  }, []);
  return (
    <Dialog onOpenChange={setOpen} open={open}>
      <DialogContent showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>{t("quit.title")}</DialogTitle>
          <DialogDescription>{left > 0 ? t("quit.body", { count: left }) : t("quit.safe")}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button onClick={() => setOpen(false)} variant="outline">
            {t("quit.stay")}
          </Button>
          <Button onClick={() => void backend.quit()}>{t("quit.leave")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
