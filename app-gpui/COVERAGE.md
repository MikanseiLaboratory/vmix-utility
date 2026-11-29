# v2 → v3 (GPUI) feature coverage

- Branch: `feat/gpui-v3`
- v2 baseline: `master` @ `3b8d154` (v2.5.0)
- Last updated: 2026-11-30

## Status legend

| Status | Meaning |
| --- | --- |
| 完了 | Implemented in `app-gpui` and verified |
| POC | Shell / navigation only, no production behavior |
| 未着手 | Not started |
| 再利用 | v2 Rust logic can be reused after Tauri decoupling |
| 置換 | Tauri plugin / webview feature replaced with a native crate |
| 維持 | Kept as-is (web page / external contract) |
| 廃止 | No longer needed after leaving the webview |

## Summary

- **v2 feature inventory: 100% mapped.** All 33 Tauri commands, 10 navigation pages, 2 secondary windows, 5 Tauri plugins, the tray, the HTTP/WebSocket server, settings, updater, and packaging are listed below.
- **GPUI implementation: substantial port in progress.** Shell, connections, inputs, video lists, seeker, blank, shortcuts, logs, settings, about, multiview, HTTP/WS, Windows tray and two secondary windows are implemented. Remaining: signed update install, installer validation, full i18n, cross-platform tray, final parity audit.
- **Do not treat this matrix as "done".** It is the checklist that defines v3.0 parity.

| Area | v2 items | Mapped | Implemented in GPUI |
| --- | ---: | ---: | ---: |
| Pages (nav) | 10 | 10 | 0 (shell + placeholders) |
| Secondary windows | 2 | 2 | 0 |
| Tauri commands | 33 | 33 | 0 |
| Tauri plugins | 5 | 5 | 0 |
| Tray / close-to-tray | 2 | 2 | Windows native tray + close-to-tray verified; macOS/Linux pending |
| HTTP/WS server + Multiview web | 1 | 1 | 0 (keep core) |
| Settings / config | 4 groups | 4 | 0 |
| Updater / packaging / CI | 5 | 5 | 0 |

### Implementation snapshot (2026-11-30)

| Area | State |
| --- | --- |
| Core config / connection manager / logging | ✅ Live |
| Connections page | 🚧 Add/connect/disconnect/remove, label, auto-refresh, status, network scan; per-connection polling pending |
| Input Manager | 🚧 Live table, rename/delete; search/copy/sort pending |
| Logs | 🚧 Basic in-memory view with config/connect logs |
| List Manager | 🚧 VideoLists/items/SelectIndex; popout and host selector pending |
| Video Seeker | 🚧 Timeline slider, transport/seek/Mark In/Out/frame marks; keyboard pending |
| Settings / About | 🚧 Config UI and links; save/theme verification pending |
| HTTP/WS + Multiview | ✅ Ported server, startup/Save apply, GPUI Multiview, live WS snapshot |
| Blank Generator | 🚧 Black/Transparent bulk AddInput; creation QA pending |
| Shortcut Generator | 🚧 795-function catalog, parameter builder, URL/Script, copy, Tally; batch mode pending |
| Other pages | ⬜ Placeholder |
| Tray / HTTP server / updater / packaging | 🚧 Tray (Windows), HTTP and update check done; signed install/installer validation pending |

Verified against vMix 30.0.0.25 Pro on 127.0.0.1:8088.

## 1. Pages

| # | v2 page | Main v2 features | v3 approach | Status |
| --- | --- | --- | --- | --- |
| 1 | Connections | Connection list, add/edit/delete, connect/disconnect, status/version/edition/preset, auto-refresh interval, network scan, labels | GPUI table + forms, core connection manager, network scanner | 未着手 |
| 2 | Shortcut Generator | vMix function catalog, parameter editor, URL/Script generation, `+=` / `-=` offsets, copy | GPUI form + function catalog (reuse shortcuts data) | 未着手 |
| 3 | Blank Generator | Bulk creation of Blank / Colour inputs, count, naming, colour | GPUI form + core vMix `AddInput` | 未着手 |
| 4 | Input Manager | Input list, add/remove, select, state, search/filter | GPUI table + core vMix commands | 未着手 |
| 5 | List Manager | List inputs, items, selected index, open standalone window | GPUI table + core list commands + secondary window | 未着手 |
| 6 | Video Seeker | Connection/video select, timeline seek, frame field, transport, Mark In/Out, keyboard | GPUI controls + core vMix transport | 未着手 |
| 7 | Multiview | Enable multiviewer, open browser page, HTTP server requirement | GPUI settings + existing web page (維持) | 未着手 |
| 8 | Logs | App/server logs, source/level/text filters, follow tail, copy | GPUI list + core log buffer | 未着手 |
| 9 | Settings | Theme, locale, density, HTTP server, multiviewer, logging, updates, donation | GPUI settings pages + core config | 未着手 |
| 10 | About | App info, version/git, license, links, donation, update check | GPUI static page + updater | 未着手 |
| 11 | List Manager window | Secondary window for list management | `open_window` + shared core state | 未着手 |
| 12 | Video list window (`SingleVideoList`) | Per-list standalone window, item select | `open_window` + core list state | 未着手 |
| 13 | Donation dialog | First-run / 30-day donation prompt | GPUI modal + shared config | 未着手 |

## 2. Tauri commands (33)

All commands are currently Tauri `#[tauri::command]`; v3 replaces the IPC boundary with direct core-service calls and GPUI actions.

| Command | Domain | v3 target | Status |
| --- | --- | --- | --- |
| `send_vmix_function` | vMix | Core vMix service | 未着手 |
| `get_vmix_inputs` | vMix | Core vMix service | 未着手 |
| `get_vmix_video_lists` | vMix | Core vMix service | 未着手 |
| `select_video_list_item` | vMix | Core vMix service | 未着手 |
| `connect_vmix` | Connection | Core connection manager | 未着手 |
| `disconnect_vmix` | Connection | Core connection manager | 未着手 |
| `get_vmix_status` | Connection | Core connection manager | 未着手 |
| `get_vmix_statuses` | Connection | Core connection manager | 未着手 |
| `set_auto_refresh_config` | Connection | Core config / poller | 未着手 |
| `get_auto_refresh_config` | Connection | Core config | 未着手 |
| `get_all_auto_refresh_configs` | Connection | Core config | 未着手 |
| `update_connection_label` | Connection | Core config | 未着手 |
| `get_connection_labels` | Connection | Core config | 未着手 |
| `save_settings` | Settings | Core config | 未着手 |
| `save_app_settings` | Settings | Core config | 未着手 |
| `get_app_settings` | Settings | Core config | 未着手 |
| `set_logging_config` | Logging | Core logging | 未着手 |
| `get_logging_config` | Logging | Core logging | 未着手 |
| `get_logs` | Logging | Core logging buffer | 未着手 |
| `get_app_info` | App | Core app metadata | 未着手 |
| `open_logs_directory` | Window/OS | GPUI opener (`open`) | 未着手 |
| `open_list_manager_window` | Window | GPUI `open_window` | 未着手 |
| `open_video_list_window` | Window | GPUI `open_window` | 未着手 |
| `get_video_list_windows_diagnostic` | Window | GPUI window registry / diagnostics | 未着手 |
| `check_for_updates` | Update | `core::updater::check` (GitHub latest) | 実装済み（確認のみ） |
| `get_update_info` | Update | `UpdateInfo` stored in Settings | 実装済み |
| `install_update` | Update | Signed package + feed | 未着手 |
| `get_network_interfaces_command` | Network | Core network scanner | 未着手 |
| `scan_network_for_vmix_command` | Network | Core network scanner | 未着手 |
| `should_show_donation_prompt` | Donation | Core config | 未着手 |
| `dismiss_donation_prompt` | Donation | Core config | 未着手 |
| `get_http_server_state` | Server | Core axum server | 未着手 |
| `get_vmix_runtime_state` | vMix | Core vMix runtime state | 未着手 |

## 3. Tauri plugins, windows and tray

| v2 feature | v2 implementation | v3 replacement | Status |
| --- | --- | --- | --- |
| Auto-update | `tauri-plugin-updater` + `latest.json` | GitHub latest check + Open release; signed install/feed pending | 確認実装済み |
| Open URL/file | `tauri-plugin-opener` | `open` / `opener` crate | 置換予定 |
| Native dialogs | `tauri-plugin-dialog` | `rfd` | 置換予定 |
| Single instance | `tauri-plugin-single-instance` (focus existing) | `single-instance` crate + GPUI focus | 置換予定 |
| Browser defaults | `tauri-plugin-prevent-default` | Drop (no webview) | 廃止 |
| Tray menu | Tauri `TrayIconBuilder` (Show / Check Update / Quit) | `gpui-tray` (Windows Shell_NotifyIcon, macOS AppKit, Linux SNI) | 置換予定 |
| Close to tray | `WindowEvent::CloseRequested` hides window | Win32 hide + tray restore (Windows) | 実装済み（Windows） |
| VideoList popout | Tauri `open_video_list_window` | GPUI secondary window | 実装済み（スナップショット） |
| List Manager popout | Tauri `open_list_manager_window` | GPUI secondary window | 実装済み（スナップショット） |
| Multi-window | Webview windows: main / list manager / video lists | GPUI `open_window`: List Manager + VideoList windows | 実装済み（スナップショット、更新は次段階） |
| Window/state events | Tauri `emit` / `listen` | GPUI entities + channels | 未着手 |

## 4. HTTP / WebSocket server (kept)

The built-in server is UI-independent and stays in the core crate.

| Endpoint / feature | v2 behavior | v3 |
| --- | --- | --- |
| `GET /` | Index page | 維持 |
| `GET /multiview` | Multiview web page | 維持 |
| `GET /ws` | Live snapshots (broadcast) | 維持 |
| HTTP server settings | Enable, port, bind, status/URLs | Core config + Settings UI |
| Auto-refresh while no client | Backoff | 維持 |

The Multiview browser UI and the WebSocket contract are **not** ported to GPUI; they remain web assets served by the core server. This is intentional so external browser/multiview usage is unchanged.

## 5. Settings, config and platform behavior

| Area | v2 | v3 |
| --- | --- | --- |
| Config file | `%APPDATA%/com.flowingspdg.vmix-utility/config.json` | Keep path/schema; migrate in place (no user action) |
| Connections / labels | JSON config | Core config |
| App settings | Theme, locale, density, HTTP server, multiviewer | Core config + GPUI settings |
| Logging | File + in-memory buffer, level | Core logging; GPUI Logs page |
| Theme | Auto / Light / Dark (MUI) | GPUI theme; Mica / vibrancy; high-contrast fallback |
| i18n | ja / en JSON (i18next) | Reuse ja/en strings or a Rust i18n layer |
| Donation prompt | Config + MUI dialog | Core config + GPUI modal |
| Window state | Tauri window | GPUI window bounds/state (small-screen layout) |

## 6. Packaging, updater and CI

| Item | v2 | v3 |
| --- | --- | --- |
| Windows | MSI + NSIS, `.sig` | MSI/NSIS (or Inno Setup) + signed updater feed |
| macOS | DMG (aarch64/x64) + `.app.tar.gz`, ad-hoc sign | DMG + app.tar.gz, Developer ID signing/notarization |
| Linux | AppImage / deb / rpm + `.sig` | AppImage / deb / rpm |
| Updater feed | `latest.json` (Tauri minisign) | v3 signed feed (`gpui-auto-update`) + v2-compatible bridge |
| v2 → v3 update | Tauri updater only understands its own artifacts | Add a v2.5.x transitional "download/run v3 installer" updater, or make v3 artifacts Tauri-updater compatible |
| CI | `test-build.yml` (matrix) + `release.yml` (tag) | `gpui-ci.yml` + `gpui-release.yml` (Windows NSIS, locally verified) | 実装済み（Windows） |
| Discord notify | `discord-notify.yml` | Keep |

## 7. Non-functional coverage

| Requirement | v2 | v3 target | Validation |
| --- | --- | --- | --- |
| Windows 10/11 | Primary | Primary | POC + release QA |
| macOS / Linux | Released | Keep if GPUI/platform crates allow | POC + CI |
| GPU-less VM / RDP | Webview works | **GPUI is GPU-only (no software renderer)** | Must decide; currently a blocker |
| Japanese IME | Webview IME | GPUI text input/IME | POC input test |
| Small screens | MUI responsive | Compact layout / min 1280×720 | UI review |
| Memory usage | Webview baseline | Lower target; measure RSS at idle and under polling | Benchmark vs v2 |
| Startup | Tauri | Measure cold start | Benchmark |
| Glass / Mica | No | GPUI + `gpui-kit` Mica / vibrancy | POC on Win11 |
| Tray | Tauri tray | Native Win32 `Shell_NotifyIcon` | Windows 実装済み |
| Accessibility | MUI | GPUI accessibility (limited) | Review |

## 8. Verification method

The matrix above was checked against the code:

- `app/src-tauri/src/commands.rs` → 33 `#[tauri::command]` entries (listed above)
- `app/src/components/Layout.tsx` → 10 navigation pages
- `open_list_manager_window` / `open_video_list_window` + `SingleVideoList.tsx` → 2 secondary windows
- `app/src-tauri/Cargo.toml` / `lib.rs` → 5 Tauri plugins, tray, close-to-tray
- `app/src-tauri/src/web_server.rs` → `/`, `/multiview`, `/ws`
- `app/src-tauri/src/types.rs` / `state.rs` → settings, logging, donation, connections
- `.github/workflows` → test/release/notify

Mechanical check: `bun app-gpui/scripts/check-coverage.mjs` (from the repository root) compares the v2 code with this document and passes with 33/33 commands, 10 pages, 5 plugins and 3 HTTP routes.

**Coverage conclusion:** the v2 inventory is complete; the GPUI implementation has started with the shell only. Phase 0 (POC) and the phases in `README.md` are required before v3 can claim parity.
