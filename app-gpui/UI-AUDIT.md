# v2 → v3 UI/UX audit

Compared with the v2.5.0 screenshots (`app-window3.png` Connections,
`app-window6.png` Video Seeker) at the same 1120×720 window size.

## Verdict

v3 is stronger in navigation structure, typography, i18n, page headers and
component consistency. v2 is still denser for live operator work: it exposes a
connection selector and refresh interval on the Seeker page, and a table with
explicit columns on Connections. The concrete regressions found during this
audit were fixed; the remaining differences are listed below.

## Fixed during the audit

| Finding | Fix |
| --- | --- |
| Input state showed `Paused` in Japanese UI | Localized `Running` / `Paused` / `Completed` / `Offline`; state colors now green/amber/red |
| Shortcut Generator had no Send action despite the v2 behavior | Added a Send button wired to the core vMix service |
| Function list repeated the name as its description (`Cut` / `Cut`) | Description is shown only when it differs from the name |
| Selected-function header repeated the description | Same conditional description in the builder |
| Tally/batch controls were raw divs unlike other pages | Converted to the shared Button component |
| Seeker did not show muted state or Mark In/Out values | Added a Muted chip and an `IN … · OUT …` value chip |
| Mark values stayed visible after switching videos | Clear the local mark values on video selection |
| Blank page had a duplicated header badge | Removed the redundant action badge |

## Screenshots

- `tmp-test/fixed-inputs2.png` — localized input states
- `tmp-test/fixed-seeker.png` — Muted + Mark value chips
- `tmp-test/fixed-shortcut-builder2.png` — Send / Tally / batch controls

## Remaining differences (intentional or follow-up)

1. **Connection selector / refresh interval on Seeker**: v3 exposes the current
   connection in the top bar (click → Connections) instead of a selector on the
   page. Switching hosts takes one extra navigation. A compact selector is a
   good future addition.
2. **Connections presentation**: v2 uses a dense table with columns; v3 uses
   cards with chips. The cards are easier to scan on narrow screens but lose the
   side-by-side column comparison.
3. **Pulse display toggle**: v2 has a "show pulse" switch on Connections; v3
   always displays status dots and does not expose that toggle.
4. **Mica/acrylic**: gpui-kit 0.11 has no Mica API; v3 uses opaque elevated
   surfaces. True transparency exposed the desktop wallpaper and was rejected.
5. **macOS/Linux native tray runtime** remains a platform follow-up; Windows
   tray behavior is implemented and verified.

## Verification

- 10 pages captured at 1120×720.
- Input table scrolls to all 35 rows (page scroll).
- Build succeeds; core tests remain at 19 passing.
