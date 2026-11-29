/**
 * Chunk planner for landing the playhead on a requested time.
 *
 * vMix's SetPosition snaps back to the previous keyframe, so a paused input
 * cannot reach an arbitrary frame directly. The only way past a keyframe is
 * playback: play the remainder and pause. This planner aims every chunk short
 * of the gap so timing jitter cannot overshoot, and slows down as the gap
 * shrinks because a frame is only 1000/fps ms.
 */

export interface SeekChunk {
  /** Playback rate to use for this chunk. */
  rate: number;
  /** How long to play, in wall-clock milliseconds. */
  holdMs: number;
}

export const SEEK_SLOW_RATE = 0.25;
export const SEEK_MEDIUM_RATE = 0.5;
export const SEEK_FAST_RATE = 4;
/** Gaps up to this many frames are played slowly for precision. */
export const SEEK_SLOW_GAP_FRAMES = 7;
/** Gaps up to this many frames are played at half speed. */
export const SEEK_MEDIUM_GAP_FRAMES = 20;
export const SEEK_MAX_SLOW_HOLD_MS = 900;
export const SEEK_MAX_MEDIUM_HOLD_MS = 600;
export const SEEK_MAX_FAST_HOLD_MS = 600;
export const SEEK_MIN_HOLD_MS = 50;

/**
 * Plan one playback chunk for a positive gap, or `null` when the gap is
 * already within tolerance or is too small to play without overshooting.
 */
export function planSeekChunk(
  gapMs: number,
  frameMs: number,
  toleranceMs: number,
): SeekChunk | null {
  if (!Number.isFinite(gapMs) || gapMs <= toleranceMs) {
    return null;
  }
  if (!Number.isFinite(frameMs) || frameMs <= 0) {
    return null;
  }

  const frames = gapMs / frameMs;
  const rate = frames <= SEEK_SLOW_GAP_FRAMES
    ? SEEK_SLOW_RATE
    : frames <= SEEK_MEDIUM_GAP_FRAMES
      ? SEEK_MEDIUM_RATE
      : SEEK_FAST_RATE;
  const aim = gapMs * (rate === SEEK_SLOW_RATE ? 0.85 : 0.5);
  const maxHold = rate === SEEK_SLOW_RATE
    ? SEEK_MAX_SLOW_HOLD_MS
    : rate === SEEK_MEDIUM_RATE
      ? SEEK_MAX_MEDIUM_HOLD_MS
      : SEEK_MAX_FAST_HOLD_MS;
  const holdMs = Math.round(Math.min(maxHold, Math.max(SEEK_MIN_HOLD_MS, aim / rate)));

  // The minimum hold can ask for more media time than the gap; skip instead of
  // overshooting, the caller will stop when it cannot make progress.
  if (holdMs * rate > gapMs) {
    return null;
  }

  return { rate, holdMs };
}