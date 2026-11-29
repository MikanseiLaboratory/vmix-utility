import { describe, expect, test } from 'bun:test';
import { clampFrame, frameToMillis, millisToFrame } from '../src/utils/markValue';

// vMix does not report an input's frame rate, so the page converts between
// frame numbers and milliseconds with a nominal frame rate. A mark is applied
// by seeking to the converted position and then calling MarkIn/MarkOut, so
// these conversions are what turns a typed frame into a playhead position.
describe('frameToMillis', () => {
  test('converts whole frames into milliseconds', () => {
    expect(frameToMillis(0, 30)).toBe(0);
    expect(frameToMillis(1, 30)).toBe(33);
    expect(frameToMillis(30, 30)).toBe(1000);
    expect(frameToMillis(3000, 30)).toBe(100000);
  });

  test('is used for other nominal frame rates', () => {
    expect(frameToMillis(25, 25)).toBe(1000);
    expect(frameToMillis(1, 60)).toBe(17);
  });

  test('never emits a fractional or negative position', () => {
    for (let frame = -5; frame <= 3000; frame += 1) {
      const millis = frameToMillis(frame, 30);
      expect(Number.isInteger(millis)).toBe(true);
      expect(millis).toBeGreaterThanOrEqual(0);
    }
  });

  test('falls back to zero for unusable input', () => {
    expect(frameToMillis(Number.NaN, 30)).toBe(0);
    expect(frameToMillis(Number.POSITIVE_INFINITY, 30)).toBe(0);
    expect(frameToMillis(100, 0)).toBe(0);
  });
});

describe('millisToFrame', () => {
  test('converts milliseconds into frame numbers', () => {
    expect(millisToFrame(0, 30)).toBe(0);
    expect(millisToFrame(999, 30)).toBe(30);
    expect(millisToFrame(1000, 30)).toBe(30);
    expect(millisToFrame(20921, 30)).toBe(628);
  });

  test('never returns a negative frame', () => {
    expect(millisToFrame(-1000, 30)).toBe(0);
  });

  test('falls back to zero for unusable input', () => {
    expect(millisToFrame(Number.NaN, 30)).toBe(0);
    expect(millisToFrame(1000, 0)).toBe(0);
  });
});

describe('clampFrame', () => {
  test('keeps frames inside the clip', () => {
    expect(clampFrame(-1, 10000, 30)).toBe(0);
    expect(clampFrame(0, 10000, 30)).toBe(0);
    expect(clampFrame(150, 10000, 30)).toBe(150);
    // 10000 ms at 30 fps is frame 300.
    expect(clampFrame(301, 10000, 30)).toBe(300);
    expect(clampFrame(999999, 10000, 30)).toBe(300);
  });

  test('rounds to a whole frame', () => {
    expect(clampFrame(12.6, 10000, 30)).toBe(13);
  });

  test('treats a non-numeric frame as the start', () => {
    expect(clampFrame(Number.NaN, 10000, 30)).toBe(0);
  });
});
