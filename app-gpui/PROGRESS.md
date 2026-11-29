# v3 (GPUI) implementation progress

- Branch: `feat/gpui-v3`
- v2 baseline: `master` @ `3b8d154` (v2.5.0)
- Updated: 2026-11-30

## Done

- **Live vMix vertical slice (verified 2026-11-30)** against vMix 30.0.0.25 Pro:
  - Loads the existing v2 `config.json` (same path/schema).
  - Connects to 127.0.0.1:8088 and shows Connected, version/edition, preset,
    PGM/PVW.
  - Input Manager lists all 34 inputs with number/title/type/state.
  - Logs page reads the in-memory core buffer.
- `core`: `config.rs`, `logging.rs`, `vmix.rs`, `service.rs`
  - v2-compatible config load/save and default config.
  - ConnectionManager: connect/disconnect, parallel status, inputs, video
    lists, runtime state, send function, SelectIndex.
  - `Core` service saves the connection list after changes.
- GPUI: Tokio runtime, unbounded event channel, GPUI event loop, 750ms
  status poller, Connections/Inputs/Logs pages.

- `app-gpui` GPUI shell with 10-page navigation, Japanese labels, compact
  layout, dark theme, and window title. Verified on Windows 11.
- UI foundation moved to `gpui-kit 0.11.0` (GPUI 0.3.14 base) for the
  component library, theming, assets and accessibility.
- `app-gpui/COVERAGE.md`: all v2 commands/pages/windows/plugins/server/
  settings/packaging mapped to v3.
- `app-gpui/scripts/check-coverage.mjs`: mechanical v2 inventory check
  (33/33 commands, 10 pages, 5 plugins, 3 HTTP routes).
- `app-gpui/core`: Tauri-independent core crate with:
  - `types.rs` (v2 config/state/transport types)
  - `http_client.rs` (vMix HTTP wrapper)
  - `vmix_cache.rs` (80ms XML cache)
  - `network_scanner.rs` (LAN scan; now takes connected hosts instead of
    Tauri `AppState`)

## Done (round 2)

- Connections: add & connect form, label editing, auto-refresh chips
  (off/200ms/400ms/1s/3s), remove/connect actions.
- Configured hosts are kept as `Disconnected` rows when a status fetch times
  out, so they can be retried instead of disappearing.
- Input Manager: rename (`SetInputName`) and delete (`RemoveInput`) with
  confirm, scrollable table, long titles truncated.
- Logs: config load and vMix connect events.
- Config policy: a valid v2 `config.json` is no longer rewritten at startup;
  only user changes save it.

## Done (round 3)

- Connections: network interface selection and scan, result rows with Add &
  Connect, "not found" state, scan start/finish logs. Verified on Ethernet 6
  (192.168.3.44): 6 s scan, 0 vMix hosts (localhost is excluded as connected).
- List Manager: loads VideoLists for the selected host, renders items, selects
  via `SelectIndex`, loading/empty states. The running vMix preset has no
  VideoList inputs, so the empty state was verified.
- Logs shows the config load and scan start/finish entries.

## Done (round 4)

- Video Seeker: runtime polling, video selection, Play/Pause/Restart,
  ±1 s / ±5 s seek, seek-to-frame, Mark In/Out at the playhead, Reset Marks,
  and frame-specified Mark In/Out.
- Core: frame/millisecond conversion with tests, seek/transport/mark methods,
  actual-frame read-back after vMix's keyframe snap.
- Verified on vMix 30 input 34 (`機銃.mp4`, 23.744 s):
  - -5 s: 13.947 s → 8.942 s; +5 s: 8.942 s → 12.946 s (keyframe snap).
  - Mark Out at requested frame 418 applied at the reached keyframe
    (12.946 s, frame 388), and the toast reported the actual frame.
- Test side effect: the input's MarkOut became 12946; MarkIn was restored to
  8008. The old MarkOut 13947 is not a keyframe and could not be restored via
  `SetPosition` (it snaps to 12946). The UI now documents keyframe snapping.

## Done (round 5)

- Settings: theme/density/language choices, default vMix IP/port, HTTP server
  port/bind, Multiviewer toggle, logging level/file, Save, Open logs directory.
  Startup theme now follows the saved setting (Auto maps to dark for now).
- About: v3.0.0, repository/org/Twitch/Discord/license links, PolyForm Shield.
- Blank Generator: Black/Transparent, count with 1..max validation, warnings,
  confirmation step and an `AddInput` loop, then input-list refresh.
- App version bumped to 3.0.0; added the `open` crate.
- Rendering and build verified. Settings Save/theme application and actual
  Blank creation were not verified through input automation (and creating
  inputs on the running vMix was avoided); verify manually or in the final QA.

## Done (round 6)

- Ported the v2 HTTP/WebSocket server (`web_server.rs` + `web/` assets) into
  the core crate. Added `server_log!`, `HttpServerStatus: Default`, server
  handles on `ConnectionManager`, and `Core::apply_server_settings`.
- The GPUI app starts the server from the saved settings at launch and applies
  changes on Settings Save. Added the Multiview page: server status/URLs,
  vMix host, input (mix-first), composed URL, Open in browser.
- Verified on v3 (v2 app stopped to free the port):
  - v3 owns `192.168.3.44:8089`.
  - `GET /multiview` → 200 (14901 bytes); `GET /` → 200.
  - `WS /ws?host=127.0.0.1` → 9212-byte `vmix-state` snapshot, vMix 30.0.0.25,
    35 inputs, active 2.
  - Logs show "HTTP server listening", "Polling 127.0.0.1" and the WebSocket
    client connect/disconnect.
  - Headless Edge loaded the Multiview page and reported "Mix2/Mix3 has no
    layers" because those mix inputs have no layers in this vMix preset.
- Port conflict note: the v2 Tauri app was stopped so v3 could bind 8089. It
  reported the bind error correctly before the restart.

## Review-ready PR (round 27)

- Final CI (Windows build+tests, macOS app package, Linux deb package) is green.
- PR #313 is marked ready for review and reports MERGEABLE.
- Windows functional parity, signed update download/silent install, live/reused
  secondary windows, seeker keys, i18n and packaging are in place.
- Remaining follow-ups: native tray runtime on macOS/Linux, notarization/signing
  of non-Windows packages, native Mica. vMix itself is Windows-only, so the
  Windows target is the functional reference.

## Optional silent update install (round 26)

- Updates tab exposes an opt-in "Install silently after download" switch.
- A verified installer is launched with `/S` (NSIS) or `msiexec /qn` (MSI),
  then QuitApp is queued so the app exits while the installer runs.
- Default behavior remains opening the wizard. Real installation needs a newer
  signed release; the branch and UI path are implemented but not executed.
- Remaining: macOS/Linux tray runtime, Mica, final QA/PR readiness.

## Signed update artifacts (round 25)

- Reused the v2 minisign public key for v3 update verification.
- UpdateInfo now exposes the `.sig` asset for the selected installer; the
  downloader verifies SHA-256 and the detached minisign signature before
  opening the installer.
- The Windows release job now signs `dist/*.exe` with the Tauri signer using
  `TAURI_SIGNING_PRIVATE_KEY` and refuses to publish an unsigned updater.
- Core tests: 19 passing. Silent execution/restart is still not implemented;
  the signed installer is opened for the user.

## Cross-platform packaging (round 24)

- CI now installs cargo-packager on macOS/Linux and verifies the outputs:
  macOS `.app` and Linux `.deb` both build successfully.
- The release workflow gained macOS and Linux jobs: macOS app zip, Linux deb,
  uploaded as artifacts and attached to the GitHub release.
- Packages are unsigned; macOS notarization and Linux repository signing remain.
- Remaining: native tray runtime on macOS/Linux, signed update feed, Mica,
  final runtime QA and PR readiness.

## Cross-platform CI build (round 23)

- Added macOS and Linux jobs to `gpui-ci.yml`; Linux installs the X11/Wayland/
  xkbcommon/font/vulkan development packages.
- Initial Linux link failed on `-lxkbcommon-x11`; adding
  `libxkbcommon-x11-dev` made all three jobs green.
- Windows: core tests + build; macOS: build; Linux: build. This verifies the
  shared GPUI code compiles cross-platform, not runtime behavior.
- Remaining: macOS/Linux tray + packaging, signed feed, final runtime QA.

## Seeker keyboard shortcuts (round 22)

- The Video Seeker page is a focusable key target (focus on nav entry/click).
- Space toggles Play/Pause, arrows seek ±1s/±5s (Shift), I/O set marks and R
  resets; a hint line documents the keys.
- Verified with Space: position advanced 10.944 → 12.946 while the page had
  focus, then paused again.
- Remaining: signed feed/platform distribution, native Mica, final regression
  sign-off.

## Update integrity and Blank QA (round 21)

- GitHub release asset digests (`sha256:...`) are verified before the downloaded
  installer is opened; core tests cover installer selection and the digest path.
- Real vMix QA for Blank creation: one Black Blank was created (35 → 36 inputs),
  the toast/count updated, then the test input was removed through RemoveInput
  (back to 35).
- Removed the duplicated Blank header badge; neutral opaque surfaces kept after
  the transparency experiment.
- Remaining: code signing/signed feed, macOS/Linux distribution, seeker keys,
  native Mica, final regression sign-off.

## Window reuse and focus (round 20)

- Secondary List Manager / VideoList windows are tracked by list number and a
  single List Manager handle. Reopening activates the existing window instead
  of creating a duplicate; closed handles are replaced.
- Verified: two consecutive Pop out clicks leave exactly one VideoList window.
- Combined with the 2s live refresh, secondary windows now behave like v2
  pop-outs.
- Remaining: signed updater/platform work, seeker keyboard, native Mica, final
  QA.

## Live secondary windows (round 19)

- List Manager / VideoList windows now start a Tokio task that fetches
  `video_lists` every 2 seconds and a GPUI task that applies the snapshot.
- Verified live: selecting item 4 through vMix `SelectIndex` updated the open
  VideoList window (selected badge and title) within the poll interval.
- Window headers localized (`host:port · n items`).
- Remaining: window reuse/focus, platform tray/packaging, signed updater,
  seeker keyboard, final QA.

## Parity audit and draft PR (round 18)

- Shortcut Generator now sends the composed function/parameters through the
  core vMix service, covering the v2 `send_vmix_function` behavior.
- Rewrote COVERAGE.md with the actual 10-page, 33-command, 2-window,
  plugin/tray/updater status, verification evidence and known gaps.
- Opened draft PR #313 (base `master`, head `feat/gpui-v3`) for review while the
  platform/signing gaps are finished.
- Known gaps: signed updater feed/silent install, macOS/Linux tray and
  packaging, live secondary windows, seeker keyboard shortcuts, native Mica.

## Update install and donation lifecycle (round 17)

- GitHub release assets are screened for a Windows setup `.exe` (fallback
  `.msi`); Download & install fetches the installer to a temp directory and
  opens it. Signature verification and silent replacement remain.
- Donation prompt follows the v2 lifecycle: first launch and then at most once
  every 30 days, recorded in `donation_prompt`; "Don't show again" persists the
  permanent dismissal.
- Added neutral gradient/elevated opaque surfaces. True transparency was
  reverted because it exposed the desktop wallpaper through the window.
- Core tests include installer-asset selection.

## Native dialog and credits (round 16)

- Logs now has Export logs using a native `rfd` save dialog. The dialog runs on a
  worker thread and delivers the chosen path through the app event channel, so
  GPUI's main-thread borrow is not re-entered (verified: the app stays alive
  while the dialog is open).
- About now includes the v2 Developer-page content: special thanks (FlowingSPDG,
  Guleruun), project/repository links, license summary, full LICENSE text in a
  scroll area and a GitHub license link.
- `rfd` added to the app dependency; Windows native dialog verified.
- Remaining: automatic update install, cross-platform tray, live secondary
  windows, seeker keyboard shortcuts, Glass/Mica, parity audit and PR.

## List, Multiview and window i18n (round 15)

- List Manager: shared page header, list cards with icon/meta, selected item
  chips, per-list Pop out and the List Manager window action.
- Multiview: shared header, server state badge, URL card with Copy/Open,
  highlight-input grid with scroll and "all inputs".
- Secondary List / VideoList windows now use the language pack for titles,
  counts, selected/disabled badges, Select buttons and footers.
- Shortcut parameters/batch labels localized.
- Remaining: seeker keyboard shortcuts, native dialogs, Glass/Mica treatment,
  full parity audit and PR.

## Settings tabs and localization (round 14)

- Settings is split into General / Server / Logging / Updates tabs using
  `TabBar`; booleans use `Switch`, and the Save action is in the page header.
- External language packs were verified with a German `de.json`: navigation,
  section labels and buttons switch without a rebuild; missing keys fall back
  to English. The selector is generated from the packs.
- Language changes also update input placeholders.
- 920×700 layout verified: the sidebar collapses to an icon rail and the
  Settings tabs/cards remain usable.
- Remaining: List Manager / Multiview restyle, full i18n for secondary windows
  and the Shortcut builder, seeker keyboard shortcuts.

## i18n and UI system (current)

- i18n is key-based (English phrases are keys). `locales/en.json` and
  `locales/ja.json` are embedded; additional languages are loaded from
  `<config>/com.flowingspdg.vmix-utility/locales/<code>.json` at startup, so a
  new language needs only a JSON file. Unknown keys fall back to English.
- The Settings language selector is generated from the available packs.
- Shell: full Lucide icon set (`AllAssets`), grouped sidebar, top status bar,
  page headers, primary/outline/ghost/danger buttons, consistent cards.
- Reworked pages: Connections (card list + add modal), Input Manager (table,
  search, badges, icon actions), Video Seeker (large timeline, transport,
  marks/frame panel), Blank Generator, Logs (filters, level colors, copy),
  About (hero, links, license, donation modal).
- Shortcut Generator now uses the shared page header and a carded function
  list.
- Remaining: Settings tabbed sections, List/Multiview restyle, complete
  secondary-window i18n, keyboard shortcuts.

## Updates and packaging (round 13)

- `core/src/updater.rs`: GitHub Releases latest lookup, tag/version comparison
  (including `gpui-v` tags), release notes/url; 17 core tests pass.
- Settings → Updates: current version, automatic check 1.5 s after launch,
  manual Check, status and Open release. Verified "最新版です（v3.0.0）。".
- Windows packaging/CI: `[package.metadata.packager]` (NSIS, icons), `gpui-ci.yml`
  (test/build) and `gpui-release.yml` (NSIS installer, portable zip, release).
  Locally built `dist/vmix-utility-gpui_3.0.0_x64-setup.exe` (8.8 MB) with
  cargo-packager 0.11.8; the installer is unsigned.
- Signed automatic installation and the v2→v3 feed bridge remain.

## Secondary windows (round 12)

- Added a `VideoList` popout window (820×620) from each list on List Manager.
- Added a `List Manager` window (900×700) showing every VideoList and item.
- Item selection calls `SelectIndex` on the live connection, updates the window's
  selected/disabled state and reports the selected file in the footer.
- Verified both windows and selecting item 1 of VideoList #35; the main page
  refreshed to selected 1.
- Windows use snapshots at open time; live refresh, window reuse/focus and
  per-window subscriptions remain.

## Shortcut Generator (round 9)

- Loaded all 795 shortcuts from the v2 JSON catalog; searchable function list
  and a parameter builder with `=` / `+=` / `-=` operators.
- Generates the HTTP API URL with percent-encoded relative values
  (`Duration=%2B%3D1000`) and the raw Script API form (`Duration+=1000`).
- Copy URL/Script to the clipboard and open the Tally page; uses the selected
  vMix host/port.
- Verified Cut and Fade on the live connection, including clipboard copy.
- Batch mode: toggles a per-input list, replaces/append `Input` with each input
  key, supports per-row copy and Copy all. Verified 35 distinct URLs on the
  live connection.
- Favorites remain.

## Video Seeker timeline (round 8)

- Added a normalized 0..1000 timeline slider with a `SliderEvent` subscription.
- The thumb follows the polled playhead; while dragging it shows a preview time
  and suppresses polled thumb updates; Release seeks to the mapped position.
- Verified on vMix 30 input 34: clicking 50% moved 12.946 s to 10.944 s (vMix
  snapped to a keyframe) and the thumb followed the actual position.
- Keyboard shortcuts (Space / arrows / I/O) remain to be implemented.

## Desktop integration (round 7)

- Single instance: `single-instance` guards
  `com.flowingspdg.vmix-utility.v3`; a second launch restores/focuses the
  existing window via Win32 `FindWindowW` + `SetForegroundWindow` and exits 0.
  Verified by launching a second process: only one app instance remained.
- Selection states: setting and chip controls now use an accent border and
  foreground when selected (9 controls).
- Tray: native Windows notification area icon (`tray_win.rs`) using a hidden
  Win32 window, `Shell_NotifyIconW`, Show/Quit menu items and a dedicated
  message-loop thread. Close-to-tray hides the window; the tray Show item or a
  second launch restores it.
  - Verified NIM_ADD, close→hidden, second-launch restore and WM_COMMAND Quit.
  - The earlier `gpui-tray` failure was a Low integrity label on the DSH-built
    exe (Win32 error 5), not a GPUI incompatibility. Local testing needs
    `icacls <exe> /setintegritylevel Medium`; packaged releases are unaffected.
  - Windows only for now; macOS/Linux tray remains.

## UI/UX overhaul (current)

- Added a theme-derived `Palette` (light/dark) and a brand blue accent; removed
  hard-coded colors so both themes stay legible.
- New shell: sidebar sections (production / tools / system), active-item accent
  rail, global connection and HTTP-server pills, bottom status bar, global toast
  overlay and dismissible error strip.
- Responsive layout: below 1000 px the sidebar collapses to an 84 px label rail
  and the content padding tightens (verified at 900x700).
- Input Manager: live search with filtered counts; 35 inputs load at startup so
  the status bar is meaningful.
- Clearer actions: blue primary accent, quieter secondary controls, explicit
  selected states, pluralised connection counts.
- Verified dark and light themes, the 900x700 rail, and the Mix input search on
  the live vMix connection.

## UI language

- Navigation and page headings are now locale-specific, with no bilingual
  labels: Japanese uses `接続` / `Blank作成` / `Input管理` / `List管理` / `ログ` /
  `設定` / `アプリについて`; English uses `Connections` / `Blank Generator` /
  `Input Manager` / `List Manager` / `Logs` / `Settings` / `About`.
- The Settings language choice changes the labels immediately; Save persists.
  Body paragraphs and buttons still need a full translation pass.

## In progress

- Video Seeker: slider, keyboard shortcuts, Play/Pause and playhead-mark
  real-vMix verification.
- Shortcut Generator, i18n switching.
- Per-connection auto-refresh polling (settings persist but the UI still polls
  at a fixed 750 ms).
- List Manager host selector and popout/secondary window; Input Manager
  search/copy/sort.
- Tray, updater, packaging.

## Next tasks

1. **Core config/service** (`core/src/config.rs`, `core/src/vmix.rs`)
   - Load/save `%APPDATA%/com.flowingspdg.vmix-utility/config.json`
     (same schema as v2; settings migrate in place).
   - Connection manager: connect/disconnect/status, inputs, video lists,
     select list item, send function, runtime state.
   - Auto-refresh task and event channel.
2. **GPUI app state**
   - Tokio runtime on a background thread; command/event channels; `cx.spawn`
     updates entities.
   - Load config at startup; connect to the last vMix host.
3. **Connections page**
   - List/edit connections, connect/disconnect, status/version/preset,
     auto-refresh interval, network scan, labels.
4. **Input Manager** table + selection; **List Manager** + secondary windows.
5. **Video Seeker** with Mark In/Out (v2.5 behavior preserved).
6. **Logs / Settings / About**; then **Shortcut Generator / Blank Generator /
   Multiview**.
7. **Tray / single instance / dialogs / opener / updater**.
8. **HTTP/WS server + Multiview web** from core.
9. **Packaging / CI / v2→v3 updater bridge**.
10. **Parity audit + real vMix 30 QA + PR**.

## Design decisions

- `gpui-kit 0.11.0` is the UI base. It depends on `gpui-pre 0.3.14`; pin the
  version and update deliberately.
- Tokio runs on a dedicated runtime; GPUI never blocks. Core events are sent
  through channels and applied with `cx.spawn`/entity updates.
- Keep the v2 config path and schema so existing users keep their settings.
- Keep the axum HTTP/WebSocket server and Multiview web UI in the core; only
  the desktop UI moves to GPUI.
- The v2 Tauri app stays untouched until v3 reaches parity.

## Known blockers

- GPUI is GPU-only; GPU-less VM/RDP support must be decided before release.
- v2 (Tauri updater) → v3 update format needs a transitional updater.
- Japanese IME, Mica/glass, tray, updater and packaging still need POC
  validation with gpui-kit.
- GPUI/GPUI Kit are pre-1.0; pin versions and expect migration work.
