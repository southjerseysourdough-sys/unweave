// The one motion speed, matching --speed and --ease in index.css.
export const EASE = [0.2, 0, 0, 1] as const;
export const quick = { duration: 0.16, ease: EASE };
/** For whole panels, which have further to travel. */
export const panel = { duration: 0.38, ease: EASE };
