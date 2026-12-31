import { memo, useEffect, useRef } from "react";
import { useSettings } from "@/lib/settings";
import type { View } from "@/lib/view";

type Props = {
  peaks: Uint8Array | undefined;
  perSecond: number;
  view: View;
  color: string;
  dim: boolean;
  gain: number;
  /** Peaks are changed in place, so this says when to draw again. */
  drawn: number;
};

/**
 * One lane's waveform. The drawing is from Prisjam's Lanes.tsx (MIT OR Apache-2.0), commit
 * 997636c. wavesurfer.js draws a whole file at once, and these fill in while they're found.
 */
export const Wave = memo(function Wave({ peaks, perSecond, view, color, dim, gain, drawn }: Props) {
  const ref = useRef<HTMLCanvasElement>(null);
  const theme = useSettings((s) => s.theme);
  // biome-ignore lint/correctness/useExhaustiveDependencies: drawn stands for the peaks' content, and theme for the color's
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || !peaks) return;
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const w = Math.max(1, Math.floor(canvas.clientWidth * dpr));
      const h = Math.max(1, Math.floor(canvas.clientHeight * dpr));
      if (canvas.width !== w) canvas.width = w;
      if (canvas.height !== h) canvas.height = h;
      ctx.clearRect(0, 0, w, h);
      ctx.fillStyle = getComputedStyle(canvas).getPropertyValue(color).trim();
      ctx.globalAlpha = dim ? 0.24 : 1;
      // Rounded bars with air between them.
      const bar = Math.max(2, Math.round(2.5 * dpr));
      const gap = Math.max(1, Math.round(1.5 * dpr));
      const scale = Math.sqrt(gain) * 0.96;
      const perPixel = (view.span * perSecond) / w;
      const first = view.start * perSecond;
      ctx.beginPath();
      for (let x = 0; x < w; x += bar + gap) {
        const from = Math.max(0, Math.floor(first + x * perPixel));
        const to = Math.max(from + 1, Math.floor(first + (x + bar + gap) * perPixel));
        let peak = 0;
        for (let k = from; k < to && k < peaks.length; k++) peak = Math.max(peak, peaks[k] ?? 0);
        // A square root keeps quiet passages visible.
        const tall = Math.min(h, Math.max(bar, Math.sqrt(peak / 255) * scale * h));
        ctx.roundRect(x, (h - tall) / 2, bar, tall, bar / 2);
      }
      ctx.fill();
    };
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(canvas);
    return () => observer.disconnect();
  }, [peaks, perSecond, view, color, dim, gain, drawn, theme]);
  return <canvas className="block h-full w-full" ref={ref} />;
});
