# v3 (GPUI) implementation progress

- Branch: `feat/gpui-v3`
- v2 baseline: `master` @ `3b8d154` (v2.5.0)
- Updated: 2026-11-30

## Done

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

## In progress

- Core service: config load/save, connection manager, runtime state, logging
  buffer, auto-refresh polling.
- GPUI/Tokio bridge and app state.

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
