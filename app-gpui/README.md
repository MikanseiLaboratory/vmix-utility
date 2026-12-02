# vmix-utility v3 — GPUI migration

This directory is the starting point for the v3 rewrite described in
[Issue #311](https://github.com/MikanseiLaboratory/vmix-utility/issues/311):
keep the same vMix features and target OSes, replace Tauri/React with GPUI,
and modernise the UI while reducing memory usage.

## Current status

**Phase 0 (POC) — shell only.**

- A GPUI window with the v2 navigation (10 pages), a compact dark layout,
  Japanese labels, and a status bar.
- Navigation is clickable; each page is a placeholder.
- No vMix connection, core services, tray, Mica/glass, updater or packaging
  yet.

**Verified on 2026-11-30 (Windows 11):**

- `cargo build` succeeds with `gpui-kit = "0.11.0"` (GPUI 0.3.14, component/theme/assets layers).
- The window opens, the 10 navigation items work, and Japanese labels render.
- A window title, the compact 1120×720 layout and the dark theme are in place.
- Not yet verified: Japanese IME input, Mica/glass, tray, vMix, updater.

The complete v2 inventory and the v3 target for every page, command, plugin,
window, server endpoint and packaging item is in
[COVERAGE.md](./COVERAGE.md).

## Coverage check

```powershell
bun app-gpui/scripts/check-coverage.mjs
```

The script compares the v2 code with COVERAGE.md and currently reports:

- 33 / 33 Tauri commands mapped (no missing, no extra)
- 10 navigation pages
- 5 Tauri plugins
- 3 HTTP routes (`/`, `/multiview`, `/ws`)

It is a mechanical inventory check, not an implementation-parity check.

## Run

```powershell
cd app-gpui
cargo run
```

The app uses `gpui-kit = "0.11.0"` (GPUI 0.3.14 base,
Apache-2.0), which provides the component library, theming, assets and
accessibility support needed for the full v3 UI.

## Migration plan

### Phase 0 — POC and go/no-go

- [x] Branch and GPUI shell
- [x] v2 feature inventory (COVERAGE.md)
- [x] GPUI window builds and runs on Windows 10/11; Japanese labels render
- [ ] Japanese IME input and small-screen layout
- [ ] vMix connection (`vmix-rs`) and a few commands
- [ ] Tray (`gpui-tray`), single instance, dialog (`rfd`), opener
- [ ] Mica / vibrancy (`gpui-kit` or platform APIs)
- [ ] Updater spike and v2 → v3 handoff
- [ ] MSI/NSIS packaging
- [ ] **GPU-less VM / RDP check** (GPUI is GPU-only; see blockers)

Go/no-go requires all of the above, or an explicit decision to drop the
affected requirement.

### Phase 1 — Core extraction

Create a Tauri-independent core crate:

- connections and config (`config.json` path/schema preserved)
- vMix client, XML cache and runtime state (`vmix-rs`, `reqwest`)
- axum HTTP/WebSocket server + Multiview assets (kept as-is)
- logging, log buffer, network scanner, app/version info
- update metadata and donation state

The 33 Tauri commands become ordinary core-service methods. Tokio runs on a
dedicated runtime; GPUI gets updates through channels/`cx.spawn` and entities.
The existing Tauri app keeps working against the same core during migration.

### Phase 2 — GPUI shell and design system

- App lifecycle, main window, secondary windows (list manager, video lists)
- Theme: light/dark/auto, Mica/vibrancy, high-contrast fallback
- Components: tables, forms, dialogs, toasts, tabs, status chips, menus
- ja/en strings, Japanese typography, IME-safe text fields
- Compact layout for 1280×720 and multi-monitor/DPI
- Tray, close-to-tray, single instance, keyboard shortcuts

### Phase 3 — Feature parity

Port in this order, checking each against COVERAGE.md:

1. Connections
2. Input Manager
3. List Manager (+ secondary window)
4. Video Seeker
5. Logs
6. Settings
7. Shortcut Generator
8. Blank Generator
9. Multiview (browser page stays; GPUI only hosts settings/launch)
10. About / Developer
11. Donation dialog

Replace plugins as pages need them (updater, opener, dialog, single-instance,
tray).

### Phase 4 — Packaging, updater and v2 → v3

- Windows MSI/NSIS, macOS DMG/app.tar.gz, Linux AppImage/deb/rpm
- Code signing/notarization (macOS), signing (Windows), updater signatures
- v3 signed update feed with rollback
- **v2 → v3:** ship a v2.5.x transitional updater that downloads and runs the
  v3 installer, instead of trying to make Tauri's updater understand a new
  bundle format. Keep v2 LTS until v3 is stable.
- CI: add a GPUI build/check job; keep the release matrix and Discord notify.

### Phase 5 — QA and rollout

- Windows 10/11, NVIDIA/Intel/AMD, multi-monitor, 100–200% DPI, Japanese IME
- vMix 26–30, many inputs, 24h soak, memory/startup benchmarks vs v2
- Beta channel → v3.0.0; v2 migration guide and rollback plan

## Known blockers / risks

1. **GPU-only rendering.** GPUI has no CPU/software fallback; GPU-less VMs,
   RDP sessions and machines with broken drivers can fail at startup. A WARP
   fallback is an open RFC upstream. If those environments must be supported,
   GPUI is currently a no-go.
2. **Tauri → GPUI updater.** The formats differ; the v2 → v3 bridge is a
   separate deliverable.
3. **UI rewrite.** 10 pages + 2 windows, currently ~240 KB of React/TSX.
4. **GPUI pre-1.0.** Pin versions; expect breaking changes.
5. **macOS/Linux packaging and signing** must be rebuilt outside Tauri.

## Non-goals for the POC

- No v2 code is removed or modified yet.
- No release artifacts are produced from `app-gpui` yet.
- The Multiview web page and WebSocket contract are not ported to GPUI.
