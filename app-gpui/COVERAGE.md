# v2 → v3 (GPUI) feature coverage

- Branch: `feat/gpui-v3`
- v2 baseline: `master` @ `3b8d154` (v2.5.0)
- Updated: 2026-11-30 (round 17)
- Verified against vMix 30.0.0.25 Pro on `127.0.0.1:8088`

## Verdict

Windows functional parity is implemented and exercised against a live vMix
instance. The remaining gaps are platform distribution (macOS/Linux tray and
packaging) and the signed updater feed/silent install. The v2 "Developer" page
is represented by the v3 "About" page, which includes the same credits, support
links and full license text.

| Area | v2 items | Implemented | Remaining |
| --- | ---: | ---: | --- |
| Navigation pages | 10 | 10 | — |
| Secondary windows | 2 | 2 | — |
| Tauri commands | 33 | 32 functional, 1 diagnostic N/A | signed install |
| Tauri plugins | 5 | 4 replaced, 1 dropped | updater signature/feed |
| Tray / close-to-tray | 2 | Windows | macOS/Linux |
| HTTP/WS + Multiview | 1 | 1 | — |
| Settings / config / i18n | 4 groups | 4 | — |
| Packaging / CI | 5 | Windows NSIS; macOS app and Linux deb build in CI/release | signing/notarization, tray runtime |
| Desktop UX | — | Glass-like elevated surfaces, icon rail | native Mica unavailable |

## 1. Pages

| # | v2 page | v3 implementation | Status |
| --- | --- | --- | --- |
| 1 | Connections | Connection cards, add modal, labels, connect/disconnect, status/preset, auto-refresh, network scan | 完了 |
| 2 | Shortcut Generator | 795-function catalog, parameter editor, `+=`/`-=`, URL/Script, copy, Send, Tally, batch | 完了 |
| 3 | Blank Generator | Black/Transparent bulk `AddInput`, count, confirmation | 完了 |
| 4 | Input Manager | Table, search, rename, remove, state/type badges | 完了 |
| 5 | List Manager | List cards, item chips, `SelectIndex`, pop-out | 完了 |
| 6 | Video Seeker | Timeline slider, transport, seek/frame, Mark In/Out/reset, snap hints, keyboard | 完了 |
| 7 | Multiview | Server state, URL copy/open, highlight input grid | 完了 |
| 8 | Logs | Level/search filters, colored rows, copy, native export dialog | 完了 |
| 9 | Settings | General/Server/Logging/Updates tabs, Switches, Save, i18n locale packs | 完了 |
| 10 | About / Developer | App info, repository/support links, special thanks, license summary + full text, donation | 完了 |
| 11 | List Manager window | GPUI secondary window, all lists/items, item select, live 2s refresh | 完了 |
| 12 | VideoList window | GPUI secondary window per list, select/disabled/selected, live 2s refresh | 完了 |
| 13 | Donation dialog | First-run / 30-day prompt, dismiss/permanent dismissal, manual Support button | 完了 |

## 2. Tauri commands (33)

The IPC boundary is replaced by direct `vmix-utility-core` service calls and GPUI
actions.

| Command | v3 implementation | Status |
| --- | --- | --- |
| `send_vmix_function` | `Shortcut Generator → Send`, core `send_function` | 完了 |
| `get_vmix_inputs` | `load_inputs` → `AppEvent::Inputs` | 完了 |
| `get_vmix_video_lists` | `load_video_lists` | 完了 |
| `select_video_list_item` | List page + secondary windows | 完了 |
| `connect_vmix` | Connection card / add modal | 完了 |
| `disconnect_vmix` | Connection card | 完了 |
| `get_vmix_status` | Status poll / refresh | 完了 |
| `get_vmix_statuses` | 750 ms poller and manual refresh | 完了 |
| `set_auto_refresh_config` | Auto-refresh chips | 完了 |
| `get_auto_refresh_config` | Config store | 完了 |
| `get_all_auto_refresh_configs` | Config store | 完了 |
| `update_connection_label` | Card label editor | 完了 |
| `get_connection_labels` | Config store | 完了 |
| `save_settings` | Settings Save | 完了 |
| `save_app_settings` | Settings Save + locale/theme | 完了 |
| `get_app_settings` | Shell startup | 完了 |
| `set_logging_config` | Settings → Logging | 完了 |
| `get_logging_config` | Config store | 完了 |
| `get_logs` | Logs page snapshot | 完了 |
| `get_app_info` | About / version | 完了 |
| `open_logs_directory` | `open` crate | 完了 |
| `open_list_manager_window` | GPUI `open_window` | 完了 |
| `open_video_list_window` | GPUI `open_window` | 完了 |
| `get_video_list_windows_diagnostic` | Not needed: windows open directly; no registry diagnostic | N/A |
| `check_for_updates` | GitHub latest release check | 完了 |
| `get_update_info` | `UpdateInfo` in Updates tab | 完了 |
| `install_update` | SHA-256 + minisign asset verification, then open installer | 一部（サイレント未対応） |
| `get_network_interfaces_command` | Core scanner | 完了 |
| `scan_network_for_vmix_command` | Connections network scan | 完了 |
| `should_show_donation_prompt` | 30-day config logic | 完了 |
| `dismiss_donation_prompt` | Modal close / Don’t show again | 完了 |
| `get_http_server_state` | Status pill + Multiview | 完了 |
| `get_vmix_runtime_state` | Video Seeker poller | 完了 |

## 3. Plugins, windows and tray

| Feature | v3 replacement | Status |
| --- | --- | --- |
| Open URL/file | `open` crate | 完了 |
| Native dialogs | `rfd` log export on a worker thread | 完了 |
| Single instance | `single-instance` + Win32 focus existing | 完了 |
| Prevent defaults | No webview; not needed | 廃止 |
| Auto-update | GitHub check + signed asset download/open | 一部（サイレント） |
| Tray menu | Native Win32 `Shell_NotifyIcon` (Show/Quit) | Windows 完了 |
| Close to tray | Win32 hide + tray/second-instance restore | Windows 完了 |
| VideoList popout | GPUI secondary window with live 2s refresh | 完了 |
| List Manager popout | GPUI secondary window with live 2s refresh | 完了 |

## 4. i18n, theme and UX

- Key-based language packs: embedded `en`/`ja`; external
  `<config>/locales/<code>.json`; unknown keys fall back to English.
- Language selector generated from packs; placeholders update on switch.
- No hard-coded Japanese UI literals remain in `main.rs`.
- Theme tokens and density; 920×700 icon-rail layout verified.
- About/Developer credits, support links, full license text and donation flow.
- Glass-style neutral gradient + elevated opaque surfaces (true transparency
  was reverted because it exposed the desktop wallpaper; gpui-kit 0.11 has no
  Mica API).

## 5. Packaging and CI

| Platform | Status |
| --- | --- |
| Windows | NSIS installer built locally (`cargo-packager 0.11.8`), `gpui-ci.yml`, `gpui-release.yml` |
| macOS | `.app` built/zipped in CI and release (unsigned); runtime tray pending |
| Linux | `.deb` built in CI and release (X11/Wayland deps); runtime tray pending |

- Installer is unsigned.
- `install_update` downloads and opens the installer; it does not silently
  replace the running app or verify a minisign signature.

## 6. Verification evidence

- Live vMix: 35 inputs, statuses, list selection (List #35 item 1), seeker
  seek/transport/marks (including Space/arrow/mark keys), shortcut
  URL/Script/copy/batch/Send, Multiview `/` and `/ws`.
- Blank creation: 1 Black Blank via the UI (35 → 36 inputs), removed again → 35.
- Update download verifies the GitHub asset `digest` (sha256) when provided and
  requires a detached minisign signature (`.sig`) for the installer.
- Native tray: NIM_ADD, close-to-tray, second-instance restore, tray Quit.
- Native save dialog: opens while the app continues (worker thread).
- Language pack: German `de.json` loaded without rebuild.
- Core tests: 19 passing (`cargo test -p vmix-utility-core`).

## 7. Known gaps / next work

1. Silent installer execution (signature verification is implemented).
2. macOS/Linux tray runtime and signed/notarized packages.
3. —
5. Native Mica/acrylic (needs a different shell integration; gpui-kit 0.11
   exposes no Mica API).
6. Final parity sign-off, real vMix regression matrix, PR review.
