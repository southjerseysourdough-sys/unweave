// Numbers and names as people read them. The first four come from Unreel.

/** 83.4 becomes 1:23.4, and an hour or more becomes 1:01:23.4. */
export function formatTime(seconds: number, decimals = 1): string {
  const unit = 10 ** decimals;
  const total = Math.round(Math.max(0, seconds) * unit);
  const whole = Math.floor(total / unit);
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const s = String(whole % 60).padStart(2, "0");
  const clock = h > 0 ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
  return decimals > 0 ? `${clock}.${String(total % unit).padStart(decimals, "0")}` : clock;
}

/** How long something is: 0.7 sec, or 3:06 from a minute up. */
export function lengthText(seconds: number, decimals = 1): string {
  return seconds < 59.95 ? `${seconds.toFixed(decimals)} sec` : formatTime(seconds, 0);
}

export function formatSize(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = "";
  for (const next of units) {
    if (value < 999.5) break;
    value /= 1000;
    unit = next;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${unit}`;
}

export function rateName(hertz: number): string {
  return `${Number((hertz / 1000).toFixed(3))} kHz`;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

/** A volume as decibels, from 1 being unchanged. */
export function gainText(gain: number): string {
  if (gain <= 0.001) return "−∞ dB";
  const db = 20 * Math.log10(gain);
  if (Math.abs(db) < 0.05) return "0 dB";
  return `${db > 0 ? "+" : "−"}${Math.abs(db).toFixed(1)} dB`;
}

/** How far over the limit, rounded up so that turning it down by this much is enough. */
export const roundUp = (db: number) => Math.ceil(db * 10 + 0.5) / 10;
