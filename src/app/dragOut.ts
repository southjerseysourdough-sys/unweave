// Dragging finished stems out of the window, straight into a DAW.
import { type PointerEvent, useState } from "react";
import { toast } from "sonner";
import { backend } from "@/lib/backend";
import { t } from "@/lib/i18n";
import { filesToDrag } from "@/lib/songs";
import { LANES, type StemId } from "@/lib/stems";
import { useSettings } from "@/lib/settings";

/** True while our own files are being dragged, so dropping them here does nothing. */
export const dragOut = { active: false };

/** The picture under the pointer: a card with a thread for each stem. */
function picture(label: string, colors: string[]): string {
  const canvas = document.createElement("canvas");
  const [width, height] = [220, 44];
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const style = getComputedStyle(document.documentElement);
  const color = (name: string) => style.getPropertyValue(name).trim();
  ctx.fillStyle = color("--popover");
  ctx.beginPath();
  ctx.roundRect(0.5, 0.5, width - 1, height - 1, 10);
  ctx.fill();
  ctx.strokeStyle = color("--input");
  ctx.stroke();
  ctx.lineWidth = 2.5;
  ctx.lineCap = "round";
  colors.forEach((name, i) => {
    const y = height / 2 + (i - (colors.length - 1) / 2) * 5;
    ctx.strokeStyle = color(name);
    ctx.beginPath();
    ctx.moveTo(14, height / 2);
    ctx.bezierCurveTo(22, height / 2, 22, y, 32, y);
    ctx.lineTo(42, y);
    ctx.stroke();
  });
  ctx.fillStyle = color("--foreground");
  ctx.font = '600 14px "Hanken Grotesk Variable", sans-serif';
  ctx.textBaseline = "middle";
  ctx.fillText(label, 54, height / 2 + 1, width - 66);
  return canvas.toDataURL("image/png");
}

/** Handlers for something that can be dragged into a DAW. Without a stem, it's all of them. */
export function useDragOut(songId: string, stem: StemId | null) {
  const [preparing, setPreparing] = useState(false);
  const onPointerDown = (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || preparing) return;
    const from = [event.clientX, event.clientY] as const;
    let held = true;
    const release = () => {
      held = false;
      stop();
    };
    const move = (e: globalThis.PointerEvent) => {
      if (Math.hypot(e.clientX - from[0], e.clientY - from[1]) < 5) return;
      window.removeEventListener("pointermove", move);
      void start();
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", release);
      window.removeEventListener("blur", release);
    };
    const start = async () => {
      setPreparing(true);
      const saved = await filesToDrag(songId);
      setPreparing(false);
      if (!saved) return stop();
      if (!held) {
        // Writing the files took longer than the drag did.
        toast.info(t("drag.again"));
        return;
      }
      stop();
      const files = stem ? saved.files.filter((file) => file.id === stem) : saved.files;
      const lanes = LANES[useSettings.getState().layout].filter((lane) => !stem || lane.id === stem);
      const label = stem ? t(`stem.${stem}`) : t("layout.count", { count: files.length });
      const image = picture(label, lanes.map((lane) => `--${lane.id}`));
      dragOut.active = true;
      const end = () => {
        // The window hears about its own drop just after this.
        setTimeout(() => {
          dragOut.active = false;
        }, 300);
      };
      try {
        await backend.startDrag(files.map((file) => file.path), image, end);
      } catch (err) {
        console.error("could not start the drag", err);
        end();
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("blur", release);
  };
  return { preparing, onPointerDown };
}
