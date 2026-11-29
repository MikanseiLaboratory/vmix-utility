import { describe, expect, test } from 'bun:test';
import {
  SEEK_FAST_RATE,
  SEEK_MAX_FAST_HOLD_MS,
  SEEK_MAX_SLOW_HOLD_MS,
  SEEK_MEDIUM_RATE,
  SEEK_MIN_HOLD_MS,
  SEEK_SLOW_GAP_FRAMES,
  SEEK_SLOW_RATE,
  planSeekChunk,
} from '../src/utils/seekPlan';

const FRAME_MS = 1000 / 30;
const TOLERANCE_MS = 15;

// vMix only seeks to keyframes, so an exact landing is played in short chunks.
// The planner must never ask for more media time than the remaining gap, or
// the pause would overshoot and the playhead would have to seek backwards.
describe('planSeekChunk', () => {
  test('does nothing once the gap is within tolerance', () => {
    expect(planSeekChunk(0, FRAME_MS, TOLERANCE_MS)).toBeNull();
    expect(planSeekChunk(TOLERANCE_MS, FRAME_MS, TOLERANCE_MS)).toBeNull();
    expect(planSeekChunk(-100, FRAME_MS, TOLERANCE_MS)).toBeNull();
  });

  test('uses slow playback for the last few frames', () => {
    const chunk = planSeekChunk(SEEK_SLOW_GAP_FRAMES * FRAME_MS, FRAME_MS, TOLERANCE_MS);
    expect(chunk).not.toBeNull();
    expect(chunk!.rate).toBe(SEEK_SLOW_RATE);
    expect(chunk!.holdMs).toBeLessThanOrEqual(SEEK_MAX_SLOW_HOLD_MS);
  });

  test('uses normal playback for medium gaps', () => {
    const chunk = planSeekChunk(300, FRAME_MS, TOLERANCE_MS);
    expect(chunk).not.toBeNull();
    expect(chunk!.rate).toBe(SEEK_MEDIUM_RATE);
  });

  test('uses fast playback for larger gaps', () => {
    const chunk = planSeekChunk(1000, FRAME_MS, TOLERANCE_MS);
    expect(chunk).not.toBeNull();
    expect(chunk!.rate).toBe(SEEK_FAST_RATE);
    expect(chunk!.holdMs).toBeLessThanOrEqual(SEEK_MAX_FAST_HOLD_MS);
  });

  test('never advances past the gap', () => {
    for (let gap = TOLERANCE_MS + 1; gap <= 12000; gap += 7) {
      const chunk = planSeekChunk(gap, FRAME_MS, TOLERANCE_MS);
      if (!chunk) continue;
      expect(chunk.holdMs).toBeGreaterThanOrEqual(SEEK_MIN_HOLD_MS);
      expect(chunk.holdMs * chunk.rate).toBeLessThanOrEqual(gap);
    }
  });

  test('keeps the minimum hold when the gap is tiny', () => {
    const chunk = planSeekChunk(20, FRAME_MS, TOLERANCE_MS);
    expect(chunk).not.toBeNull();
    expect(chunk!.holdMs).toBeGreaterThanOrEqual(SEEK_MIN_HOLD_MS);
    expect(chunk!.holdMs * chunk!.rate).toBeLessThanOrEqual(20);
  });

  test('refuses unusable input', () => {
    expect(planSeekChunk(Number.NaN, FRAME_MS, TOLERANCE_MS)).toBeNull();
    expect(planSeekChunk(1000, 0, TOLERANCE_MS)).toBeNull();
  });
});
