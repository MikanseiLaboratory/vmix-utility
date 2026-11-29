/**
 * Frame <-> millisecond conversion for the Video Seeker's Mark In/Out controls.
 *
 * vMix does not report an input's frame rate over the API, so the page works
 * with a nominal frame rate. A frame number is a UI convenience: requesting a
 * mark at frame N seeks to N / fps seconds and then calls MarkIn or MarkOut,
 * which vMix applies at the playhead it actually reached.
 */

/** Absolute position in milliseconds for a frame number. */
export function frameToMillis(frame: number, frameRate: number): number {
  if (!Number.isFinite(frame) || !Number.isFinite(frameRate) || frameRate <= 0) {
    return 0;
  }
  return Math.max(0, Math.round((frame / frameRate) * 1000));
}

/** Frame number for an absolute position in milliseconds. */
export function millisToFrame(millis: number, frameRate: number): number {
  if (!Number.isFinite(millis) || !Number.isFinite(frameRate) || frameRate <= 0) {
    return 0;
  }
  return Math.max(0, Math.round((millis * frameRate) / 1000));
}

/** Clamp a frame number to the frames that exist in a clip. */
export function clampFrame(frame: number, durationMs: number, frameRate: number): number {
  if (!Number.isFinite(frame)) {
    return 0;
  }
  const lastFrame = millisToFrame(Math.max(0, durationMs), frameRate);
  return Math.min(Math.max(0, Math.round(frame)), lastFrame);
}
