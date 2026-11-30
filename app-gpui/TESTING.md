# GPUI v3 manual regression record

Environment: Windows 11, vMix 30.0.0.25 Pro, `127.0.0.1:8088`,
`app-gpui` on `feat/gpui-v3`, locale `ja`.

The automated checks are `cargo test -p vmix-utility-core` (19 tests), the
GPUI CI build on Windows/macOS/Linux, and macOS `.app` / Linux `.deb`
packaging in CI. This file records the manual checks that
need a live vMix instance or a desktop session.

## Status

| Area | Check | Result |
| --- | --- | --- |
| Connections | Existing connection and status pill | Pass |
| Connections | Add modal, network scan, auto-refresh chips | Pass |
| Inputs | 35-input table, search, type/state badges | Pass |
| Inputs | Rename/remove confirmation | Pass |
| Lists | VideoList card, item selection via `SelectIndex` | Pass |
| Lists | Secondary window opens and refreshes every 2 s | Pass |
| Lists | Reopening a list focuses the existing window (2 clicks → 1 window) | Pass |
| Seeker | Video selector, timeline, transport, frame seek | Pass (runtime polls every 400 ms) |
| Seeker | Mark In/Out/reset | Pass |
| Seeker | External vMix Restart reflected in the UI (12.946 → 8.008) | Pass |
| Seeker | Runtime polling: external vMix Restart reflected (12.946 → 8.008) | Pass |
| Blank | Create 1 Black Blank: 35 → 36 inputs, toast/count | Pass |
| Blank | Remove the test input via `RemoveInput`: back to 35 | Pass |
| Shortcut | Function catalog, parameters, URL/Script, copy, batch | Pass |
| Shortcut | Send command through core | Pass (code path; same service as seeks) |
| Multiview | `/` page and `/ws` live snapshot | Pass |
| Logs | Filters, copy, open folder, native save dialog | Pass |
| Settings | Tabs, switches, theme/density/locale, Save | Pass |
| About | Credits, support links, license text, donation modal | Pass |
| Tray | NIM_ADD, close-to-tray, restore, quit | Pass |
| Single instance | Second launch restores the running window | Pass |
| i18n | Japanese UI; German external pack without rebuild | Pass |
| Update | Check latest GitHub release (no newer release) | Pass |
| Update | Download/install (requires a newer signed release) | Not exercised |
| Donation prompt | Auto prompt (config already permanently dismissed) | Not exercised |
| macOS/Linux | Compile in CI; runtime tray/packaging | CI only; runtime pending |

## Commands

```powershell
cd app-gpui
cargo test -p vmix-utility-core
cargo build
.\target\debug\vmix-utility-gpui.exe
```

Local Windows builds need Medium integrity for the tray when launched from the
DSH workspace:

```powershell
icacls .\target\debug\vmix-utility-gpui.exe /setintegritylevel Medium
```

## Notes

- The test Blank input was removed through vMix; the preset was returned to 35
  inputs and the VideoList selection to item 1.
- The native save dialog is opened on a worker thread; cancel/close leaves the
  app responsive.
- Transparent surfaces were rejected because the desktop wallpaper showed
  through; the UI uses opaque elevated surfaces and a neutral gradient.
- The update download verifies the GitHub `sha256` asset digest when present.
  Code signing and a signed feed are release-infrastructure work still open.
