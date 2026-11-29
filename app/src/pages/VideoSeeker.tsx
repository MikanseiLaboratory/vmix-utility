import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import Alert from '@mui/material/Alert';
import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import Card from '@mui/material/Card';
import Chip from '@mui/material/Chip';
import Divider from '@mui/material/Divider';
import FormControl from '@mui/material/FormControl';
import IconButton from '@mui/material/IconButton';
import InputLabel from '@mui/material/InputLabel';
import List from '@mui/material/List';
import ListItemButton from '@mui/material/ListItemButton';
import ListItemText from '@mui/material/ListItemText';
import MenuItem from '@mui/material/MenuItem';
import Paper from '@mui/material/Paper';
import Select from '@mui/material/Select';
import Slider from '@mui/material/Slider';
import TextField from '@mui/material/TextField';
import Tooltip from '@mui/material/Tooltip';
import Typography from '@mui/material/Typography';
import FastForwardIcon from '@mui/icons-material/FastForward';
import FastRewindIcon from '@mui/icons-material/FastRewind';
import KeyboardArrowLeftIcon from '@mui/icons-material/KeyboardArrowLeft';
import KeyboardArrowRightIcon from '@mui/icons-material/KeyboardArrowRight';
import PauseIcon from '@mui/icons-material/Pause';
import PlayArrowIcon from '@mui/icons-material/PlayArrow';
import ReplayIcon from '@mui/icons-material/Replay';
import ConnectionSelector from '../components/ConnectionSelector';
import { useConnectionSelection } from '../hooks/useConnectionSelection';
import { useToast, ToastSnackbar } from '../hooks/useToast';
import { useVMixStatus } from '../hooks/useVMixStatus';
import { vmixService, type VideoTransportInfo, type VmixRuntimeState } from '../services/vmixService';
import { clampFrame, frameToMillis, millisToFrame } from '../utils/markValue';
import { planSeekChunk } from '../utils/seekPlan';
import { seekMillis, seekRelative } from '../utils/seekValue';

const POLL_INTERVALS = [100, 200, 500, 1000];
const DEFAULT_POLL_MS = 200;
const LOCAL_HOLD_MS = 1600;
// While a jog runs, the input really plays for a few tens of milliseconds.
// Hold the paused state so the button label does not flip to "Pause".
const JOG_STATE_HOLD_MS = 1500;

// Landing on an exact frame requires playback past the keyframe. Keep the
// correction bounded so a drag release cannot run away on a long-GOP file.
const EXACT_SEEK_TOLERANCE_MS = 20;
const EXACT_SEEK_ABORT_MS = 70;
const EXACT_SEEK_BUDGET_MS = 4000;
const EXACT_SEEK_MAX_ATTEMPTS = 10;
// vMix applies SetRate asynchronously; give it a moment before Play so a
// chunk does not start at the previous rate and overshoot.
const EXACT_SEEK_RATE_SETTLE_MS = 120;
const EXACT_SEEK_SETTLE_MS = 120;
const EXACT_SEEK_STATE_HOLD_MS = 4500;
// Releasing a scrub sends one SetPosition first. If it snapped back to the
// keyframe it started from, a short playback burst closes the gap; this only
// runs when the single jump could not move the playhead.
const RELEASE_SEEK_TOLERANCE_MS = 20;
const RELEASE_SEEK_BUDGET_MS = 1800;
const RELEASE_SEEK_MAX_ATTEMPTS = 2;
const RELEASE_SEEK_MAX_FAST_HOLD_MS = 600;
const RELEASE_SEEK_MAX_MEDIUM_HOLD_MS = 800;
const RELEASE_SEEK_MAX_SLOW_HOLD_MS = 700;
// Gaps up to this long use normal playback; a timed 4x burst is too jittery
// to land reliably when only a fraction of a second is left.
const RELEASE_SEEK_MEDIUM_GAP_MS = 1000;
// Fixed width keeps the transport buttons from shifting when labels change.
const PLAY_BUTTON_MIN_WIDTH = 112;
// vMix does not expose each input's frame rate over HTTP. Steps are sent as
// time offsets, so a nominal frame length is only used for the UI readout.
const NOMINAL_FRAME_MS = 1000 / 30;
// Swipe distance that equals one frame of movement.
const PIXELS_PER_FRAME = 7;

function formatTime(ms: number): string {
  const safe = Math.max(0, Math.round(ms));
  const totalSeconds = Math.floor(safe / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const millis = safe % 1000;

  const pad = (value: number, size = 2) => String(value).padStart(size, '0');

  if (hours > 0) {
    return `${hours}:${pad(minutes)}:${pad(seconds)}.${pad(millis, 3)}`;
  }
  return `${pad(minutes)}:${pad(seconds)}.${pad(millis, 3)}`;
}

const VideoSeeker = () => {
  const { t } = useTranslation();
  const { connections } = useVMixStatus();
  const { selectedConnection, setSelectedConnection, connectedConnections } = useConnectionSelection();
  const { toast, showToast, hideToast } = useToast();

  const [runtime, setRuntime] = useState<VmixRuntimeState | null>(null);
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [dragValue, setDragValue] = useState<number | null>(null);
  const [frameText, setFrameText] = useState<string | null>(null);
  const [markFrameText, setMarkFrameText] = useState<string | null>(null);
  const [marking, setMarking] = useState(false);
  const [landing, setLanding] = useState(false);
  const [swipePx, setSwipePx] = useState(0);
  const [scrubbing, setScrubbing] = useState(false);
  const [pollInterval, setPollInterval] = useState(DEFAULT_POLL_MS);
  const [loadError, setLoadError] = useState<string | null>(null);

  const dragValueRef = useRef<number | null>(null);
  const selectedKeyRef = useRef<string | null>(null);

  const swipeStateRef = useRef<{ px: number; frames: number; active: boolean; basePos: number; target: number }>({
    px: 0,
    frames: 0,
    active: false,
    basePos: 0,
    target: 0,
  });

  const swipeLastXRef = useRef(0);
  const swipeLastTRef = useRef(0);
  const optimisticRef = useRef<{
    key: string;
    positionMs?: number;
    state?: string;
    fromMs?: number;
    until: number;
  } | null>(null);
  // Seeks run one at a time; otherwise rapid clicks each start from a stale
  // position and fight over the same playhead.
  const seekChainRef = useRef<Promise<void>>(Promise.resolve());
  // Frames requested by rapid button clicks, applied by a single worker.
  const pendingFramesRef = useRef(0);
  const frameWorkerRef = useRef(false);
  const frameWorkerPromiseRef = useRef<Promise<void> | null>(null);
  // A mark operation owns the playhead while it positions and then marks.
  const markingRef = useRef(false);
  // Every playhead action takes a token; an older exact-seek stops when it no
  // longer owns the token, so a new drag or step is never fought by the old one.
  const landingTokenRef = useRef(0);
  // Exact seeks can be cancelled, but their last playback chunk still has to
  // pause. This counts the ones still winding down so a mark can wait for it.
  const landingCountRef = useRef(0);
  // Last position known to be true, used as the base for the next step.
  const latestPositionRef = useRef(0);
  // While a seek is running, ignore polled positions for this input so the
  // slider cannot snap to a half-applied value.
  const busyKeyRef = useRef<string | null>(null);
  // vMix reports Running for the few ms of a jog; remember the state the user
  // left the input in so the transport buttons do not flip.
  const stateHoldRef = useRef<{ key: string; state: string; until: number } | null>(null);

  const frameRate = useMemo(() => 1000 / NOMINAL_FRAME_MS, []);

  const videos = runtime?.videos ?? [];

  const selectedVideo: VideoTransportInfo | null = useMemo(() => {
    if (!videos.length) {
      return null;
    }
    return videos.find((video) => video.key === selectedKey) ?? videos[0];
  }, [selectedKey, videos]);

  // Keep the selection valid as vMix inputs come and go.
  useEffect(() => {
    selectedKeyRef.current = selectedKey;
  }, [selectedKey]);

  useEffect(() => {
    dragValueRef.current = dragValue;
  }, [dragValue]);

  useEffect(() => {
    if (!videos.length) {
      if (selectedKey !== null) {
        setSelectedKey(null);
      }
      return;
    }
    if (!selectedKey || !videos.some((video) => video.key === selectedKey)) {
      setSelectedKey(videos[0].key);
    }
  }, [videos, selectedKey]);

  useEffect(() => {
    landingTokenRef.current += 1;
    setDragValue(null);
    setSwipePx(0);
    setFrameText(null);
    setMarkFrameText(null);
    swipeStateRef.current = { px: 0, frames: 0, active: false, basePos: 0, target: 0 };
    pendingFramesRef.current = 0;
    busyKeyRef.current = null;
    latestPositionRef.current = selectedVideo?.position_ms ?? 0;
  }, [selectedKey]);

  const applyOptimistic = useCallback((next: VmixRuntimeState): VmixRuntimeState => {
    const drag = dragValueRef.current;
    const selected = selectedKeyRef.current;
    const now = Date.now();
    let hold = optimisticRef.current;
    const stateHold = stateHoldRef.current;
    if (stateHold && now >= stateHold.until) {
      stateHoldRef.current = null;
    }

    if (hold && now >= hold.until) {
      optimisticRef.current = null;
      hold = null;
    }

    // A running seek owns the playhead; do not treat the polled value as
    // confirmation until it finishes.
    if (hold && hold.positionMs != null && busyKeyRef.current !== hold.key) {
      const server = next.videos.find((video) => video.key === hold?.key);
      if (server && Math.abs(server.position_ms - hold.positionMs) <= 250) {
        optimisticRef.current = null;
        hold = null;
      }
    }

    if (drag == null && !hold && !stateHoldRef.current) {
      return next;
    }

    const pending = hold;
    const sticky = stateHoldRef.current;
    const busyKey = busyKeyRef.current;
    return {
      ...next,
      videos: next.videos.map((video) => {
        if (pending && video.key === pending.key && (now < pending.until || busyKey === pending.key)) {
          return {
            ...video,
            position_ms: pending.positionMs ?? video.position_ms,
            state: pending.state ?? video.state,
          };
        }
        if (sticky && video.key === sticky.key && now < sticky.until) {
          return { ...video, state: sticky.state };
        }
        if (drag != null && selected === video.key) {
          return { ...video, position_ms: drag };
        }
        return video;
      }),
    };
  }, []);

  const patchVideo = useCallback((key: string, patch: { position_ms?: number; state?: string }, fromMs?: number) => {
    optimisticRef.current = {
      key,
      positionMs: patch.position_ms,
      state: patch.state,
      fromMs,
      until: Date.now() + LOCAL_HOLD_MS,
    };
    setRuntime((prev) => {
      if (!prev) {
        return prev;
      }
      return {
        ...prev,
        videos: prev.videos.map((video) => (video.key === key ? { ...video, ...patch } : video)),
      };
    });
  }, []);

  const refresh = useCallback(async () => {
    if (!selectedConnection) {
      setRuntime(null);
      return;
    }
    try {
      const next = await vmixService.getVmixRuntimeState(selectedConnection);
      // Track the authoritative position for the selected input so rapid
      // steps always build on the real playhead, not on an optimistic value.
      const selected = selectedKeyRef.current;
      const found = selected ? next.videos.find((video) => video.key === selected) : null;
      if (found && !busyKeyRef.current && dragValueRef.current == null) {
        latestPositionRef.current = found.position_ms;
      }
      setRuntime(applyOptimistic(next));
      setLoadError(null);
    } catch (error) {
      setLoadError(String(error));
    }
  }, [applyOptimistic, selectedConnection]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'hidden') {
        return;
      }
      void refresh();
    }, pollInterval);
    return () => window.clearInterval(timer);
  }, [refresh, pollInterval]);

  const frameMs = NOMINAL_FRAME_MS;

  const send = useCallback(
    async (functionName: string, params: Record<string, string>): Promise<boolean> => {
      if (!selectedConnection) {
        return false;
      }
      try {
        await vmixService.sendVMixFunction(selectedConnection, functionName, params);
        return true;
      } catch (error) {
        showToast(t('videoSeeker.commandFailed', { error: String(error) }), 'error');
        return false;
      }
    },
    [selectedConnection, showToast, t],
  );


  const readPosition = useCallback(async (videoKey: string): Promise<number | null> => {
    if (!selectedConnection) {
      return null;
    }
    try {
      const next = await vmixService.getVmixRuntimeState(selectedConnection);
      const video = next.videos.find((item) => item.key === videoKey);
      return video ? video.position_ms : null;
    } catch {
      return null;
    }
  }, [selectedConnection]);

  const settle = useCallback(
    () => new Promise<void>((resolve) => setTimeout(resolve, 180)),
    [],
  );

  /**
   * Run a seek after any seek already in progress. Rapid clicks therefore
   * queue up instead of all starting from the same stale position.
   */
  const enqueueSeek = useCallback((task: () => Promise<void>) => {
    const run = seekChainRef.current.then(task, task);
    // Keep the chain alive even when a task fails.
    seekChainRef.current = run.catch(() => undefined);
    return run;
  }, []);

  /**
   * Play at `rate` for `ms` of media time, then pause again. vMix cannot move
   * the playhead by less than a keyframe while paused, but playback advances
   * smoothly, so this is the only way to get sub-keyframe precision.
   */
  const playFor = useCallback(
    async (videoKey: string, ms: number, rate: number) => {
      const hold = Math.max(40, Math.round(ms / rate));
      // SetRate takes fractional speeds (0.1-4); only SetPosition needs integers.
      await send('SetRate', { Input: videoKey, Value: String(rate) });
      await send('Play', { Input: videoKey });
      await new Promise((resolve) => setTimeout(resolve, hold));
      await send('Pause', { Input: videoKey });
      await send('SetRate', { Input: videoKey, Value: '1' });
      await settle();
    },
    [send, settle],
  );

  /**
   * Step by a few frames. Slow playback keeps a forward landing close to the
   * request; a plain seek would snap to a keyframe and jump about a second.
   */
  const microStep = useCallback(
    async (videoKey: string, frames: number) => {
      const video = selectedVideo;
      if (!video || frames === 0) {
        return;
      }
      const stepMs = Math.abs(frames) * frameMs;
      const before = latestPositionRef.current;

      if (frames > 0) {
        patchVideo(videoKey, { position_ms: Math.round(before + stepMs) }, before);
        stateHoldRef.current = {
          key: videoKey,
          state: 'Paused',
          until: Date.now() + JOG_STATE_HOLD_MS,
        };
        await playFor(videoKey, stepMs, 0.25);
      } else {
        // Backwards playback is not available, so the seek snaps to a keyframe.
        // If that lands further back than requested, stay put instead of
        // jumping a whole keyframe.
        await send('SetPosition', { Input: videoKey, Value: seekMillis(before - stepMs) });
        await settle();
        const landed = await readPosition(videoKey);
        if (landed !== null && before - landed > stepMs + frameMs * 2) {
          await send('SetPosition', { Input: videoKey, Value: seekMillis(before) });
          await settle();
          const restored = (await readPosition(videoKey)) ?? before;
          latestPositionRef.current = restored;
          patchVideo(videoKey, { position_ms: restored });
          return;
        }
        if (landed !== null) {
          latestPositionRef.current = landed;
          patchVideo(videoKey, { position_ms: landed });
          return;
        }
      }

      const actual = (await readPosition(videoKey)) ?? before;
      latestPositionRef.current = actual;
      patchVideo(videoKey, { position_ms: actual });
    },
    [frameMs, patchVideo, playFor, readPosition, selectedVideo, send, settle],
  );

  /**
   * Apply queued frame steps one at a time. While clicks keep arriving, the
   * worker keeps draining the counter, so the playhead advances exactly as
   * many frames as the user asked for.
   *
   * Returns the worker's promise so callers that need the playhead to stand
   * still (marking) can wait for the in-flight steps instead of racing them.
   */
  const runFrameWorker = useCallback((): Promise<void> => {
    if (frameWorkerPromiseRef.current) {
      return frameWorkerPromiseRef.current;
    }
    const video = selectedVideo;
    if (!video) {
      return Promise.resolve();
    }
    const key = video.key;
    frameWorkerRef.current = true;
    frameWorkerPromiseRef.current = (async () => {
      busyKeyRef.current = key;
      try {
        while (pendingFramesRef.current !== 0) {
          const frames = pendingFramesRef.current;
          pendingFramesRef.current = 0;
          await microStep(key, frames);
        }
      } finally {
        if (busyKeyRef.current === key) {
          busyKeyRef.current = null;
        }
        frameWorkerRef.current = false;
        frameWorkerPromiseRef.current = null;
      }
    })();
    return frameWorkerPromiseRef.current;
  }, [microStep, selectedVideo]);

  const waitForFrameWorker = useCallback(async () => {
    const worker = frameWorkerPromiseRef.current;
    if (worker) {
      await worker.catch(() => undefined);
    }
  }, []);

  const stepFrames = useCallback(
    (frames: number) => {
      const video = selectedVideo;
      if (!video || frames === 0 || markingRef.current) {
        return;
      }
      pendingFramesRef.current += frames;
      if (Date.now() >= (optimisticRef.current?.until ?? 0) && !frameWorkerRef.current) {
        latestPositionRef.current = video.position_ms;
      }
      void runFrameWorker();
    },
    [runFrameWorker, selectedVideo],
  );

  /**
   * Move the playhead to `targetMs` with absolute seeks.
   *
   * vMix snaps SetPosition to the keyframe at or before the target. Forward
   * seeks therefore request one extra millisecond so they clear the current
   * keyframe; the real position is then read back and only the remaining
   * distance is sent, in the requested direction. The position that vMix
   * actually reports is returned so a mark can use it.
   */
  const applyLongSeek = useCallback(
    async (videoKey: string, targetMs: number, beforeMs: number): Promise<number> => {
      const video = selectedVideo;
      if (!video) {
        return beforeMs;
      }
      const forward = targetMs > beforeMs;
      const absolute = forward
        ? Math.min(video.duration_ms, targetMs + 1)
        : targetMs;

      patchVideo(videoKey, { position_ms: targetMs }, beforeMs);
      await send('SetPosition', { Input: videoKey, Value: seekMillis(absolute) });
      await settle();

      let actual = await readPosition(videoKey);
      if (actual === null) {
        patchVideo(videoKey, { position_ms: targetMs });
        return targetMs;
      }

      for (let attempt = 0; attempt < 3; attempt += 1) {
        const remaining = targetMs - actual;
        // Only close the gap in the requested direction.
        if (remaining === 0 || (remaining > 0) !== forward) {
          break;
        }
        if (Math.abs(remaining) <= 12) {
          break;
        }
        const step = remaining + (forward ? 1 : -1);
        const sign = forward ? '+=' : '-=';
        await send('SetPosition', { Input: videoKey, Value: seekRelative(sign, step) });
        await settle();
        const next = await readPosition(videoKey);
        if (next === null || next === actual) {
          break;
        }
        actual = next;
      }

      // A snap must never move the playhead further than the request.
      if (Math.abs(actual - beforeMs) > Math.abs(targetMs - beforeMs) + frameMs * 2) {
        await send('SetPosition', { Input: videoKey, Value: seekMillis(beforeMs) });
        await settle();
        actual = (await readPosition(videoKey)) ?? beforeMs;
      }

      latestPositionRef.current = actual;
      patchVideo(videoKey, { position_ms: actual });
      return actual;
    },
    [frameMs, patchVideo, readPosition, selectedVideo, send, settle],
  );

  /**
   * Move the playhead to `target`. Small steps use slow playback instead, so a
   * one-frame request can never become a one-second jump.
   */
  const seekToPosition = useCallback(
    async (targetMs: number) => {
      const video = selectedVideo;
      if (!video || markingRef.current) {
        return;
      }
      const key = video.key;
      const before = latestPositionRef.current;
      const clamped = Math.max(0, Math.min(video.duration_ms, Math.round(targetMs)));
      const delta = clamped - before;
      if (delta === 0) {
        return;
      }

      if (Math.abs(delta) <= frameMs * 3) {
        stepFrames(Math.max(1, Math.abs(Math.round(delta / frameMs))) * Math.sign(delta));
        return;
      }

      busyKeyRef.current = key;
      try {
        await applyLongSeek(key, clamped, before);
      } finally {
        busyKeyRef.current = null;
      }
    },
    [applyLongSeek, frameMs, selectedVideo, stepFrames],
  );

  /**
   * Move the playhead to `targetMs` and return the position vMix reports.
   *
   * vMix's SetPosition snaps back to the previous keyframe, so a paused input
   * cannot reach a frame between keyframes directly. This seeks to the
   * keyframe, then plays the remainder in short chunks and pauses. Chunks aim
   * short so they never overshoot; the loop is bounded by a time budget.
   *
   * Pass a landing token so a new drag or step can cancel an older correction.
   */
  const seekToExact = useCallback(
    async (videoKey: string, targetMs: number, token: number): Promise<number> => {
      const video = selectedVideo;
      if (!video) {
        return targetMs;
      }
      const target = Math.max(0, Math.min(video.duration_ms, Math.round(targetMs)));
      const deadline = Date.now() + EXACT_SEEK_BUDGET_MS;
      const holdUntil = Date.now() + EXACT_SEEK_STATE_HOLD_MS;
      const cancelled = () => token !== landingTokenRef.current;
      // Keep the last chunk rate: SetRate is asynchronous, so it only needs a
      // settle when the rate actually changes.
      let currentRate = 1;

      // Stop playback so the playhead cannot move between readback and pause.
      busyKeyRef.current = videoKey;
      stateHoldRef.current = { key: videoKey, state: 'Paused', until: holdUntil };
      landingCountRef.current += 1;
      setLanding(true);
      try {
        await waitForFrameWorker();
        await send('Pause', { Input: videoKey });
        patchVideo(videoKey, { state: 'Paused' });
        await settle();
        if (cancelled()) {
          return latestPositionRef.current;
        }

        await send('SetPosition', { Input: videoKey, Value: seekMillis(target) });
        await settle();
        if (cancelled()) {
          return latestPositionRef.current;
        }

        let actual = (await readPosition(videoKey)) ?? latestPositionRef.current;
        latestPositionRef.current = actual;
        patchVideo(videoKey, { position_ms: actual, state: 'Paused' });

        for (let attempt = 0; attempt < EXACT_SEEK_MAX_ATTEMPTS; attempt += 1) {
          const gap = target - actual;
          if (Math.abs(gap) <= EXACT_SEEK_TOLERANCE_MS || Date.now() >= deadline) {
            break;
          }
          if (cancelled()) {
            return actual;
          }

          if (gap < 0) {
            // Playback cannot go backwards; re-seek so the next chunk can play
            // forward from the keyframe before the target.
            await send('SetPosition', { Input: videoKey, Value: seekMillis(target) });
            await settle();
          } else {
            const chunk = planSeekChunk(gap, frameMs, EXACT_SEEK_TOLERANCE_MS);
            if (!chunk) {
              break;
            }
            if (chunk.rate !== currentRate) {
              await send('SetRate', { Input: videoKey, Value: String(chunk.rate) });
              await new Promise((resolve) => setTimeout(resolve, EXACT_SEEK_RATE_SETTLE_MS));
              currentRate = chunk.rate;
            }
            await send('Play', { Input: videoKey });
            await new Promise((resolve) => setTimeout(resolve, chunk.holdMs));
            await send('Pause', { Input: videoKey });
            await new Promise((resolve) => setTimeout(resolve, EXACT_SEEK_SETTLE_MS));
          }
          if (cancelled()) {
            return latestPositionRef.current;
          }

          const next = await readPosition(videoKey);
          if (next === null || next === actual) {
            break;
          }
          actual = next;
          latestPositionRef.current = actual;
          patchVideo(videoKey, { position_ms: actual, state: 'Paused' });
        }

        latestPositionRef.current = actual;
        patchVideo(videoKey, { position_ms: actual, state: 'Paused' });
        return actual;
      } finally {
        if (currentRate !== 1) {
          await send('SetRate', { Input: videoKey, Value: '1' });
        }
        busyKeyRef.current = null;
        landingCountRef.current = Math.max(0, landingCountRef.current - 1);
        if (landingCountRef.current === 0) {
          setLanding(false);
        }
        if (stateHoldRef.current?.until === holdUntil) {
          stateHoldRef.current = null;
        }
      }
    },
    [frameMs, patchVideo, readPosition, selectedVideo, send, settle, waitForFrameWorker],
  );

  /**
   * Jump to `targetMs` with a single SetPosition, then repair only if needed.
   *
   * vMix snaps that jump to the previous keyframe. When the playhead was
   * already inside that keyframe interval, the single command moves nothing,
   * so up to two short playback bursts close the remaining gap. Deliberate
   * frame jumps and marks use seekToExact, which may take longer but always
   * aims for the exact frame.
   */
  const seekOnRelease = useCallback(
    async (videoKey: string, targetMs: number, token: number): Promise<number> => {
      const video = selectedVideo;
      if (!video) {
        return targetMs;
      }
      const target = Math.max(0, Math.min(video.duration_ms, Math.round(targetMs)));
      const holdUntil = Date.now() + JOG_STATE_HOLD_MS;
      const deadline = Date.now() + RELEASE_SEEK_BUDGET_MS;
      const cancelled = () => token !== landingTokenRef.current;
      let currentRate = 1;
      busyKeyRef.current = videoKey;
      stateHoldRef.current = { key: videoKey, state: 'Paused', until: holdUntil };
      landingCountRef.current += 1;
      setLanding(true);
      try {
        await waitForFrameWorker();
        if (video.state !== 'Paused') {
          await send('Pause', { Input: videoKey });
          patchVideo(videoKey, { state: 'Paused' });
        }
        // One jump first. This is the normal path and sends one command.
        await send('SetPosition', { Input: videoKey, Value: seekMillis(target) });
        await settle();
        if (cancelled()) {
          return latestPositionRef.current;
        }

        let actual = (await readPosition(videoKey)) ?? target;
        latestPositionRef.current = actual;
        patchVideo(videoKey, { position_ms: actual, state: 'Paused' });

        // vMix snapped the jump to a keyframe. Only if that left the playhead
        // short of the target, play the remainder in at most two short bursts.
        for (let attempt = 0; attempt < RELEASE_SEEK_MAX_ATTEMPTS; attempt += 1) {
          const gap = target - actual;
          if (Math.abs(gap) <= RELEASE_SEEK_TOLERANCE_MS || gap <= 0) {
            break;
          }
          if (Date.now() >= deadline || cancelled()) {
            break;
          }

          const frames = gap / frameMs;
          let rate = 4;
          let aimRatio = 0.8;
          let maxHold = RELEASE_SEEK_MAX_FAST_HOLD_MS;
          if (frames <= 4) {
            rate = 0.25;
            aimRatio = 0.85;
            maxHold = RELEASE_SEEK_MAX_SLOW_HOLD_MS;
          } else if (gap <= RELEASE_SEEK_MEDIUM_GAP_MS) {
            rate = 1;
            aimRatio = 0.8;
            maxHold = RELEASE_SEEK_MAX_MEDIUM_HOLD_MS;
          }
          const holdMs = Math.round(Math.min(maxHold, Math.max(50, (gap * aimRatio) / rate)));
          if (holdMs * rate > gap) {
            break;
          }

          if (rate !== currentRate) {
            await send('SetRate', { Input: videoKey, Value: String(rate) });
            await new Promise((resolve) => setTimeout(resolve, EXACT_SEEK_RATE_SETTLE_MS));
            currentRate = rate;
          }
          await send('Play', { Input: videoKey });
          await new Promise((resolve) => setTimeout(resolve, holdMs));
          await send('Pause', { Input: videoKey });
          await new Promise((resolve) => setTimeout(resolve, EXACT_SEEK_SETTLE_MS));
          if (cancelled()) {
            return latestPositionRef.current;
          }

          const next = await readPosition(videoKey);
          if (next === null || next === actual) {
            break;
          }
          actual = next;
          latestPositionRef.current = actual;
          patchVideo(videoKey, { position_ms: actual, state: 'Paused' });
        }

        return actual;
      } finally {
        if (currentRate !== 1) {
          await send('SetRate', { Input: videoKey, Value: '1' });
        }
        busyKeyRef.current = null;
        landingCountRef.current = Math.max(0, landingCountRef.current - 1);
        if (landingCountRef.current === 0) {
          setLanding(false);
        }
        if (stateHoldRef.current?.until === holdUntil) {
          stateHoldRef.current = null;
        }
      }
    },
    [frameMs, patchVideo, readPosition, selectedVideo, send, settle, waitForFrameWorker],
  );

  /** Let a cancelled exact seek finish its current playback chunk and pause. */
  const waitForLanding = useCallback(async () => {
    for (let attempt = 0; attempt < 60 && landingCountRef.current > 0; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
  }, []);

  const nudge = useCallback(
    (deltaMs: number) => {
      const video = selectedVideo;
      if (!video || markingRef.current) {
        return;
      }
      landingTokenRef.current += 1;
      setDragValue(null);
      if (Math.abs(deltaMs) <= frameMs * 3) {
        stepFrames(Math.max(1, Math.abs(Math.round(deltaMs / frameMs))) * Math.sign(deltaMs));
        return;
      }
      void enqueueSeek(() => seekToPosition(latestPositionRef.current + deltaMs));
    },
    [enqueueSeek, frameMs, seekToPosition, selectedVideo, stepFrames],
  );

  const togglePlayback = useCallback(() => {
    const video = selectedVideo;
    if (!video) {
      return;
    }
    // A frame step drives Play/Pause/SetRate itself; changing them midway
    // would leave the input running or at the wrong speed. The same applies
    // while a mark is positioning the playhead.
    if (frameWorkerRef.current || markingRef.current) {
      return;
    }
    landingTokenRef.current += 1;
    setDragValue(null);
    const nextState = video.state === 'Running' ? 'Paused' : 'Running';
    patchVideo(video.key, { state: nextState });
    void send(nextState === 'Paused' ? 'Pause' : 'Play', { Input: video.key });
  }, [patchVideo, selectedVideo, send]);
  const restart = useCallback(() => {
    const video = selectedVideo;
    if (!video || markingRef.current) {
      return;
    }
    landingTokenRef.current += 1;
    setDragValue(null);
    pendingFramesRef.current = 0;
    latestPositionRef.current = 0;
    patchVideo(video.key, { position_ms: 0 });
    void send('Restart', { Input: video.key });
  }, [patchVideo, selectedVideo, send]);

  const duration = selectedVideo?.duration_ms ?? 0;
  const livePosition = selectedVideo?.position_ms ?? 0;
  const sliderValue = Math.min(dragValue ?? livePosition, duration || 0);
  const remaining = Math.max(0, duration - sliderValue);
  const currentFrame = millisToFrame(sliderValue, frameRate);

  const markLabel = useCallback(
    (kind: 'in' | 'out') => (kind === 'in' ? t('videoSeeker.markIn') : t('videoSeeker.markOut')),
    [t],
  );

  /**
   * Mark the playhead's current position without moving it. No seek is sent,
   * so a live playhead is marked at the position vMix has right now.
   */
  const markAtPlayhead = useCallback(
    async (kind: 'in' | 'out') => {
      const video = selectedVideo;
      if (!video || markingRef.current) {
        return;
      }
      landingTokenRef.current += 1;
      markingRef.current = true;
      setMarking(true);
      try {
        // A frame step owns Play/Pause, and a cancelled exact seek may still be
        // playing its last chunk. Let both settle so the mark cannot land on a
        // moving playhead.
        await waitForFrameWorker();
        await waitForLanding();
        setDragValue(null);
        const ok = await send(kind === 'in' ? 'MarkIn' : 'MarkOut', { Input: video.key });
        if (ok) {
          showToast(
            t('videoSeeker.markApplied', {
              mark: markLabel(kind),
              frame: millisToFrame(latestPositionRef.current, frameRate),
            }),
            'success',
          );
        }
      } finally {
        markingRef.current = false;
        setMarking(false);
      }
    },
    [frameRate, markLabel, selectedVideo, send, showToast, t, waitForFrameWorker, waitForLanding],
  );

  /**
   * Move the playhead to the frame in the mark field, then mark there.
   *
   * Positioning is only as exact as vMix allows: the page seeks to the
   * requested time, reads back the playhead and marks whatever vMix reports,
   * because the mark command itself takes no position argument.
   */
  const markAtFrame = useCallback(
    async (kind: 'in' | 'out') => {
      const video = selectedVideo;
      if (!video || markingRef.current) {
        return;
      }
      const raw = markFrameText?.trim();
      const parsed = raw ? Number(raw) : currentFrame;
      setMarkFrameText(null);
      if (!Number.isFinite(parsed)) {
        return;
      }
      const targetFrame = clampFrame(parsed, video.duration_ms, frameRate);
      const targetMs = frameToMillis(targetFrame, frameRate);
      const key = video.key;

      markingRef.current = true;
      setMarking(true);
      // Marking owns the playhead: drop queued steps and let the running one end.
      pendingFramesRef.current = 0;
      const token = ++landingTokenRef.current;
      setDragValue(targetMs);
      try {
        await waitForFrameWorker();
        await enqueueSeek(async () => {
          // Another drag or step took over before this task ran: do not clear
          // the existing mark for a mark that will no longer be applied.
          if (token !== landingTokenRef.current) {
            return;
          }
          // vMix clamps seeks to the current Mark In/Out range, so the mark
          // that is about to be replaced has to be cleared before moving.
          // Without this, a new In before the current In (or Out after the
          // current Out) would silently land on the old boundary.
          await send(kind === 'in' ? 'MarkResetIn' : 'MarkResetOut', { Input: key });
          const landed = await seekToExact(key, targetMs, token);
          if (token !== landingTokenRef.current) {
            return;
          }
          if (Math.abs(landed - targetMs) > EXACT_SEEK_ABORT_MS) {
            showToast(
              t('videoSeeker.markUnreachable', {
                frame: millisToFrame(landed, frameRate),
              }),
              'error',
            );
            return;
          }

          const ok = await send(kind === 'in' ? 'MarkIn' : 'MarkOut', { Input: key });
          if (ok) {
            showToast(
              t('videoSeeker.markApplied', {
                mark: markLabel(kind),
                frame: millisToFrame(landed, frameRate),
              }),
              'success',
            );
          }
        });
      } finally {
        markingRef.current = false;
        setMarking(false);
        if (token === landingTokenRef.current) {
          setDragValue(null);
        }
      }
    },
    [
      currentFrame,
      enqueueSeek,
      frameRate,
      markFrameText,
      markLabel,
      seekToExact,
      selectedVideo,
      send,
      showToast,
      t,
      waitForFrameWorker,
    ],
  );

  const resetMarks = useCallback(async () => {
    const video = selectedVideo;
    if (!video || markingRef.current) {
      return;
    }
    const ok = await send('MarkReset', { Input: video.key });
    if (ok) {
      showToast(t('videoSeeker.markResetDone'), 'success');
    }
  }, [selectedVideo, send, showToast, t]);

  const commitFrame = useCallback(() => {
    if (frameText == null) {
      return;
    }
    const parsed = Number(frameText);
    setFrameText(null);
    if (!Number.isFinite(parsed) || !selectedVideo) {
      return;
    }
    const targetMs = frameToMillis(parsed, frameRate);
    const token = ++landingTokenRef.current;
    setDragValue(targetMs);
    // Queue with the other seeks so a mark clicked right after Enter cannot
    // start positioning from a playhead this seek is still moving.
    void enqueueSeek(async () => {
      try {
        await seekToExact(selectedVideo.key, targetMs, token);
      } finally {
        if (token === landingTokenRef.current) {
          setDragValue(null);
        }
      }
    });
  }, [enqueueSeek, frameRate, frameText, seekToExact, selectedVideo]);

  // Keyboard transport: arrows step frames, space toggles playback, I/O marks.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target) {
        const tag = target.tagName.toLowerCase();
        if (tag === 'input' || tag === 'textarea' || tag === 'select' || target.isContentEditable) {
          return;
        }
      }
      if (event.metaKey || event.ctrlKey || event.altKey) {
        return;
      }

      if (event.key === 'ArrowLeft') {
        event.preventDefault();
        nudge(-frameMs);
      } else if (event.key === 'ArrowRight') {
        event.preventDefault();
        nudge(frameMs);
      } else if (event.key === ' ') {
        event.preventDefault();
        togglePlayback();
      } else if (event.key === 'i' || event.key === 'I') {
        event.preventDefault();
        if (!event.repeat) {
          void markAtPlayhead('in');
        }
      } else if (event.key === 'o' || event.key === 'O') {
        event.preventDefault();
        if (!event.repeat) {
          void markAtPlayhead('out');
        }
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [frameMs, markAtPlayhead, nudge, togglePlayback]);

  const applySwipe = useCallback(
    (px: number) => {
      const video = selectedVideo;
      if (!video || markingRef.current) {
        return;
      }
      const state = swipeStateRef.current;
      // Accumulate the whole drag. Without this, only the latest pointer
      // delta reached the frame and the readout jumped around the base.
      state.px = px;
      setSwipePx(px);
      // Swipe right scrubs forward. The drag is purely local: vMix is not
      // touched until the pointer is released, so polls cannot make the
      // readout jump back and forth.
      const frames = Math.round(px / PIXELS_PER_FRAME);
      if (frames === state.frames) {
        return;
      }
      state.frames = frames;
      state.target = Math.round(
        Math.max(
          0,
          Math.min(video.duration_ms, state.basePos + frames * frameMs),
        ),
      );
      setDragValue(state.target);
    },
    [frameMs, selectedVideo],
  );

  const onSwipeStart = useCallback((event: React.PointerEvent<HTMLDivElement>) => {
    if (!selectedVideo || markingRef.current) {
      return;
    }
    // A new gesture cancels an older landing; nothing is sent to vMix while
    // the pointer is down.
    landingTokenRef.current += 1;
    event.currentTarget.setPointerCapture(event.pointerId);
    const state = swipeStateRef.current;
    const base = latestPositionRef.current;
    state.px = 0;
    state.frames = 0;
    state.active = true;
    state.basePos = base;
    state.target = base;
    setDragValue(base);
    swipeLastXRef.current = event.clientX;
    swipeLastTRef.current = performance.now();
    setScrubbing(true);
    setSwipePx(0);
  }, [selectedVideo]);

  const onSwipeMove = useCallback((event: React.PointerEvent<HTMLDivElement>) => {
    const state = swipeStateRef.current;
    if (!state.active) {
      return;
    }
    const dx = event.clientX - swipeLastXRef.current;
    swipeLastXRef.current = event.clientX;
    swipeLastTRef.current = performance.now();
    applySwipe(state.px + dx);
  }, [applySwipe]);

  const endSwipe = useCallback(() => {
    const state = swipeStateRef.current;
    if (!state.active) {
      return;
    }
    state.active = false;
    setScrubbing(false);

    const video = selectedVideo;
    if (video) {
      // Commit the frame the drag readout stopped on. This is the only vMix
      // command of the gesture; the readout stays pinned until it lands.
      const token = ++landingTokenRef.current;
      void enqueueSeek(async () => {
        await seekOnRelease(video.key, state.target, token);
        if (token === landingTokenRef.current) {
          setDragValue(null);
        }
      });
    } else {
      setDragValue(null);
    }

    window.setTimeout(() => {
      if (!swipeStateRef.current.active) {
        setSwipePx(0);
      }
    }, 220);
  }, [enqueueSeek, selectedVideo, seekOnRelease]);


  if (connectedConnections.length === 0) {
    return (
      <Box>
        <Alert severity="info">{t('videoSeeker.noConnections')}</Alert>
      </Box>
    );
  }

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
      <Paper sx={{ p: 2 }}>
        <Box sx={{ display: 'flex', gap: 2, alignItems: 'center', flexWrap: 'wrap' }}>
          <ConnectionSelector
            selectedConnection={selectedConnection}
            onConnectionChange={setSelectedConnection}
            label={t('videoSeeker.selectConnection')}
            sx={{ flex: 1, minWidth: 240 }}
          />

          <FormControl size="small" sx={{ minWidth: 140 }}>
            <InputLabel id="video-seeker-poll-label">{t('videoSeeker.pollInterval')}</InputLabel>
            <Select
              labelId="video-seeker-poll-label"
              label={t('videoSeeker.pollInterval')}
              value={pollInterval}
              onChange={(event) => setPollInterval(Number(event.target.value))}
            >
              {POLL_INTERVALS.map((interval) => (
                <MenuItem key={interval} value={interval}>
                  {interval} ms
                </MenuItem>
              ))}
            </Select>
          </FormControl>
        </Box>

        {loadError ? (
          <Alert severity="error" sx={{ mt: 1 }}>
            {loadError}
          </Alert>
        ) : null}
      </Paper>

      <Box sx={{ display: 'flex', gap: 2, alignItems: 'flex-start', flexDirection: { xs: 'column', md: 'row' } }}>
        <Card sx={{ width: { xs: '100%', md: 320 }, flexShrink: 0 }}>
          <Typography variant="subtitle1" sx={{ px: 2, pt: 2, fontWeight: 600 }}>
            {t('videoSeeker.selectVideo')}
          </Typography>
          {videos.length === 0 ? (
            <Typography variant="body2" color="text.secondary" sx={{ p: 2 }}>
              {t('videoSeeker.noVideos')}
            </Typography>
          ) : (
            <List dense sx={{ maxHeight: 360, overflow: 'auto' }}>
              {videos.map((video) => (
                <ListItemButton
                  key={video.key}
                  selected={selectedVideo?.key === video.key}
                  onClick={() => setSelectedKey(video.key)}
                >
                  <ListItemText
                    primary={t('videoSeeker.inputLine', {
                      num: video.number,
                      name: video.short_title || video.title,
                    })}
                    secondary={`${formatTime(video.duration_ms)} · ${video.state}`}
                  />
                </ListItemButton>
              ))}
            </List>
          )}
        </Card>

        <Paper sx={{ p: 2, flex: 1, width: '100%' }}>
          {selectedVideo ? (
            <>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap', mb: 1 }}>
                <Typography variant="h6" sx={{ fontSize: '1.05rem' }}>
                  {selectedVideo.title}
                </Typography>
                <Chip size="small" label={selectedVideo.input_type} />
                <Chip
                  size="small"
                  color={selectedVideo.state === 'Running' ? 'success' : 'default'}
                  label={selectedVideo.state}
                  sx={{ minWidth: 84 }}
                />
                {selectedVideo.looping ? (
                  <Chip size="small" variant="outlined" label={`${t('videoSeeker.looping')}: ${t('videoSeeker.on')}`} />
                ) : null}
                {selectedVideo.muted ? (
                  <Chip size="small" variant="outlined" label="Muted" />
                ) : null}
              </Box>

              <Slider
                value={sliderValue}
                min={0}
                max={duration || 1}
                step={Math.max(1, frameMs)}
                disabled={!duration}
                onPointerDown={() => {
                  // A drag only updates the readout; vMix is not touched until
                  // the slider is released.
                  landingTokenRef.current += 1;
                }}
                onChange={(_event, value) => {
                  setDragValue(value as number);
                }}
                onChangeCommitted={(_event, value) => {
                  const next = value as number;
                  const token = ++landingTokenRef.current;
                  void enqueueSeek(async () => {
                    await seekOnRelease(selectedVideo.key, next, token);
                    if (token === landingTokenRef.current) {
                      setDragValue(null);
                    }
                  });
                }}
                sx={{ mt: 1 }}
              />

              <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 1 }}>
                <Typography variant="body2" fontFamily="monospace">
                  {formatTime(sliderValue)}
                </Typography>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  <TextField
                    size="small"
                    type="number"
                    label={t('videoSeeker.frame')}
                    value={frameText ?? String(currentFrame)}
                    onChange={(event) => setFrameText(event.target.value)}
                    onBlur={commitFrame}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') {
                        commitFrame();
                      }
                    }}
                    sx={{ width: 118 }}
                    slotProps={{
                      input: { sx: { py: 0.25, fontSize: '0.8rem' } },
                      htmlInput: { step: 1 },
                      inputLabel: { sx: { fontSize: '0.8rem' } },
                    }}
                  />
                  <Typography variant="body2" fontFamily="monospace" color="text.secondary">
                    -{formatTime(remaining)} / {formatTime(duration)}
                  </Typography>
                </Box>
              </Box>

              {landing ? (
                <Typography variant="caption" color="primary" sx={{ display: 'block', mt: 0.5 }}>
                  {t('videoSeeker.landing')}
                </Typography>
              ) : null}

              <Box
                onPointerDown={onSwipeStart}
                onPointerMove={onSwipeMove}
                onPointerUp={endSwipe}
                onPointerCancel={endSwipe}
                sx={{
                  position: 'relative',
                  mb: 1.5,
                  height: 64,
                  borderRadius: 3,
                  overflow: 'hidden',
                  cursor: scrubbing ? 'grabbing' : 'grab',
                  touchAction: 'none',
                  userSelect: 'none',
                  bgcolor: (theme) => (theme.palette.mode === 'dark' ? 'grey.900' : 'grey.100'),
                  border: 1,
                  borderColor: scrubbing ? 'primary.main' : 'divider',
                  transition: 'border-color 120ms ease',
                  backgroundImage:
                    'repeating-linear-gradient(90deg, rgba(128,128,128,0.28) 0px, rgba(128,128,128,0.28) 1px, transparent 1px, transparent ' +
                    `${PIXELS_PER_FRAME}px)`,
                  backgroundPositionX: `${swipePx}px`,
                }}
              >
                <Box
                  sx={{
                    position: 'absolute',
                    left: '50%',
                    top: 0,
                    bottom: 0,
                    width: 2,
                    bgcolor: 'primary.main',
                    opacity: scrubbing ? 1 : 0.55,
                    transform: 'translateX(-1px)',
                  }}
                />
                <Box sx={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                  <Box sx={{ textAlign: 'center', pointerEvents: 'none' }}>
                    <Typography variant="caption" color="text.secondary" sx={{ display: 'block' }}>
                      {t('videoSeeker.frameScrub')}
                    </Typography>
                    <Typography variant="subtitle1" fontFamily="monospace" fontWeight={600}>
                      {`${currentFrame} f`}
                    </Typography>
                  </Box>
                </Box>
                <Typography
                  variant="caption"
                  color="text.disabled"
                  sx={{ position: 'absolute', left: 10, top: '50%', transform: 'translateY(-50%)', pointerEvents: 'none' }}
                >
                  {t('videoSeeker.jogBackHint')}
                </Typography>
                <Typography
                  variant="caption"
                  color="text.disabled"
                  sx={{ position: 'absolute', right: 10, top: '50%', transform: 'translateY(-50%)', pointerEvents: 'none' }}
                >
                  {t('videoSeeker.jogForwardHint')}
                </Typography>
              </Box>

              <Divider sx={{ mb: 1.5 }} />

              <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5, flexWrap: 'wrap' }}>
                <Tooltip title={t('videoSeeker.restart')}>
                  <IconButton onClick={restart} aria-label={t('videoSeeker.restart')}>
                    <ReplayIcon />
                  </IconButton>
                </Tooltip>
                <Tooltip title={t('videoSeeker.backSecond')}>
                  <IconButton onClick={() => nudge(-1000)} aria-label={t('videoSeeker.backSecond')}>
                    <FastRewindIcon />
                  </IconButton>
                </Tooltip>
                <Tooltip title={t('videoSeeker.backFrame')}>
                  <IconButton onClick={() => nudge(-frameMs)} aria-label={t('videoSeeker.backFrame')}>
                    <KeyboardArrowLeftIcon />
                  </IconButton>
                </Tooltip>
                <Button
                  variant="contained"
                  onClick={togglePlayback}
                  startIcon={selectedVideo.state === 'Running' ? <PauseIcon /> : <PlayArrowIcon />}
                  sx={{ mx: 0.5, minWidth: PLAY_BUTTON_MIN_WIDTH }}
                >
                  {selectedVideo.state === 'Running' ? t('videoSeeker.pause') : t('videoSeeker.play')}
                </Button>
                <Tooltip title={t('videoSeeker.forwardFrame')}>
                  <IconButton onClick={() => nudge(frameMs)} aria-label={t('videoSeeker.forwardFrame')}>
                    <KeyboardArrowRightIcon />
                  </IconButton>
                </Tooltip>
                <Tooltip title={t('videoSeeker.forwardSecond')}>
                  <IconButton onClick={() => nudge(1000)} aria-label={t('videoSeeker.forwardSecond')}>
                    <FastForwardIcon />
                  </IconButton>
                </Tooltip>
              </Box>

              <Divider sx={{ my: 1.5 }} />

              <Typography variant="subtitle2" sx={{ fontWeight: 600, mb: 1 }}>
                {t('videoSeeker.marks')}
              </Typography>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
                <Typography variant="body2" color="text.secondary" sx={{ mr: 0.5 }}>
                  {t('videoSeeker.markAtCurrent')}
                </Typography>
                <Tooltip title={t('videoSeeker.markInNowHint')}>
                  <span>
                    <Button
                      size="small"
                      variant="outlined"
                      onClick={() => void markAtPlayhead('in')}
                      disabled={marking}
                    >
                      {t('videoSeeker.markIn')}
                    </Button>
                  </span>
                </Tooltip>
                <Tooltip title={t('videoSeeker.markOutNowHint')}>
                  <span>
                    <Button
                      size="small"
                      variant="outlined"
                      onClick={() => void markAtPlayhead('out')}
                      disabled={marking}
                    >
                      {t('videoSeeker.markOut')}
                    </Button>
                  </span>
                </Tooltip>
                <Button size="small" color="inherit" onClick={() => void resetMarks()} disabled={marking}>
                  {t('videoSeeker.markReset')}
                </Button>
              </Box>

              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap', mt: 1 }}>
                <TextField
                  size="small"
                  type="number"
                  label={t('videoSeeker.markFrame')}
                  value={markFrameText ?? String(currentFrame)}
                  onChange={(event) => setMarkFrameText(event.target.value)}
                  sx={{ width: 132 }}
                  slotProps={{
                    input: { sx: { py: 0.25, fontSize: '0.8rem' } },
                    htmlInput: { step: 1, min: 0 },
                    inputLabel: { sx: { fontSize: '0.8rem' } },
                  }}
                />
                <Tooltip title={t('videoSeeker.markInFrameHint')}>
                  <span>
                    <Button size="small" onClick={() => void markAtFrame('in')} disabled={marking}>
                      {t('videoSeeker.markInShort')}
                    </Button>
                  </span>
                </Tooltip>
                <Tooltip title={t('videoSeeker.markOutFrameHint')}>
                  <span>
                    <Button size="small" onClick={() => void markAtFrame('out')} disabled={marking}>
                      {t('videoSeeker.markOutShort')}
                    </Button>
                  </span>
                </Tooltip>
              </Box>

              <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mt: 1 }}>
                {t('videoSeeker.markKeyframeNote')}
              </Typography>

              <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mt: 1.5 }}>
                {t('videoSeeker.keyboardHelp')}
              </Typography>
            </>
          ) : (
            <Typography variant="body2" color="text.secondary">
              {videos.length ? t('videoSeeker.selectVideo') : t('videoSeeker.noVideos')}
            </Typography>
          )}
        </Paper>
      </Box>

      {connections.length === 0 ? (
        <Alert severity="info">{t('videoSeeker.noConnections')}</Alert>
      ) : null}

      <ToastSnackbar toast={toast} onClose={hideToast} />
    </Box>
  );
};

export default VideoSeeker;
