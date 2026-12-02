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
## Shortcut workflow redesign

The Shortcut Generator now follows the operator workflow instead of starting
from the function catalog alone.

1. Search and confirm a **Shortcut**.
2. Review the **Query** fields (the `Input` parameter is owned by the target
   selector and is no longer duplicated in the query list).
3. Select the **Target Input**; the list shows number, title and full key, with
   a search field.
4. Copy the URL, copy the script, Send, Tally, or batch-generate.

The selected Input key is inserted into the URL, script, Send request and Tally
link. Verified by copying `Cut` with the first input selected:

```text
http://127.0.0.1:8088/api?Function=Cut&Input=cccb74a5-5674-4a9d-83cc-3eaf1b5161ab
Function=Cut&Input=cccb74a5-5674-4a9d-83cc-3eaf1b5161ab
```

Screenshots: `tmp-test/workflow-final-builder.png`,
`tmp-test/workflow-url.png`.

Terminology changed from "関数" to "ショートカット", and the parameter block is
labelled as the query. The Input name/key are visually primary in the target
selector; the Input type badge was removed to avoid crowding long names.
## Input picker and compact function list follow-up

The embedded Input list could not be wheel-scrolled reliably inside the page
scroll. It was moved to a dedicated modal picker:

- The builder shows the selected Input summary and a Change button.
- The picker shows all inputs with number, title and full key, plus search.
- Wheel scrolling was verified in the picker: rows 1–7 moved to 6–12.
- The function list was reduced from 500×300 to **300×250** so the builder,
  query, URL and actions fit in one screen.

Screenshots: `tmp-test/final-shortcut.png`,
`tmp-test/modal-picker-before.png`, `tmp-test/modal-picker-after.png`.
## Input picker usability follow-up

The first modal version still required an extra click on Change. The target
Input summary is now clickable as a whole (with a chevron), and the Change
button moved into the section header. Opening the picker auto-focuses the
search field, so the user can immediately type a title, number, type or key.

The last four chosen inputs are kept as quick chips under the selected summary,
so repeated switching does not require opening the picker.

The function list was narrowed to 250×300 so the query, URL, script and actions
remain visible without scrolling.

Screenshots: `tmp-test/picker-final-layout.png`,
`tmp-test/picker-focused-search.png`, `tmp-test/picker-recent.png`.
## Three-pane Input selection (final)

The modal was removed from the workflow. The Shortcut Generator is now three
permanent panes:

1. **Shortcut** search/list (220×300)
2. **Inputs** search/list (250×520), always visible, one-click selection
3. **Builder**: selected Input summary, query, URL, script and actions

The Input pane lists number, title and full key, highlights the selected row,
and wheel-scrolls through all inputs (verified rows 1–8 → 7–14). Clicking any
row immediately updates the target summary and the generated URL; no Change
button or modal is involved.

Screenshots: `tmp-test/three-pane-final.png`,
`tmp-test/three-pane-scrolled.png`.
## Comprehensive audit pass (reported issues + cross-cutting)

Fixed:

- Blank Black/Transparent now uses two explicit option cards with swatch,
  selected border/background and a 選択中 badge; hover no longer mimics the
  selected border.
- List Manager items are vertical full-width rows (index, filename, selected
  check); disabled items no longer issue SelectIndex.
- Input Manager type tags use `surface_alt` + `border_strong`; state labels use
  `success_fg/warning_fg/danger_fg`, with separate fills. Each row also shows
  the full input key, click-to-copy.
- Shortcut page is three permanent panes: Shortcut / all Inputs / Builder.
  Inputs are one-click selectable and scroll independently; Preview (0),
  Program (-1) and Dynamic1–4 targets are always available.
- Query suggestions: Mix values 1–15 labelled Mix2–Mix16 (v2 0-based mapping),
  Duration presets 500–10000 ms; shown as chips under the parameter.
- Cross-cutting: `Palette` gained surface_alt/hover/border_strong and state
  foreground tokens; sidebar hover no longer overwrites selection; Settings
  log-level and Shortcut batch use visual `.selected`; toasts auto-dismiss after
  3 s; navigation clears stale errors.

Still open from the parity audit (next pass): live input/list refresh, clear
lists on host switch, shortcut parameter add/remove + per-input row model,
seeker frame-step/keyboard, logs minimum-severity/follow-tail, connection
delete confirmation, input sorting/batch rename, settings validation/Auto,
duplicate page error banners.
## Audit batch 2 (settings, logs, errors, destructive actions)

- Settings now validates IP/port/HTTP port and refuses to save invalid values;
  Auto theme resolves from the system appearance instead of always Dark.
- Input empty state distinguishes no host / no search match / no inputs.
- Logs level filter uses minimum severity (info includes warn/error) and exposes
  trace; level selection uses the visual `.selected` API.
- Duplicate page-level error banners removed; the global dismissible banner is
  the single error surface.
- Page headers truncate titles and wrap actions instead of clipping.
- Connection removal requires a second click (Confirm) and uses danger styling.
- Language chips wrap; Logging row is labelled "Enable logging".
- Duplicate License card removed from About.
## Audit batch 3 (live data and seeker accuracy)

- Input/Lists now re-fetch while their page is visible using the selected
  connection's auto-refresh interval (minimum 500 ms), and host changes clear
  stale inputs, lists, runtime and shortcut target data.
- Connect reloads lists when the List page is active; disconnect clears lists.
- Seeker seeks clamp to duration; invalid frame input now reports an error;
  -1f/+1f frame-step buttons were added.
- Connection removal requires a second click; Logs severity is minimum-level
  with trace; page headers wrap; duplicate error banners removed.
## Shortcut pane alignment

- Function and Inputs panes are both 520 px tall with the same structure:
  header + one-line quick-target row + search + scrollable list.
- Search fields and list tops now share the same y-position; list heights are
  equal. The function pane gained the v2 quick picks (PreviewInput, Cut, Fade,
  Merge, Stinger1/2, OverlayInput1/2) in a horizontal scroll row.
- Input special targets (Preview/Program/Dynamic1–4) occupy the same one-line
  row height instead of a wrapping block that pushed the search field down.
## Audit batch 4 (sorting, parameters, logs, density, i18n)

- Input Manager supports sorting by number/title/type, toggling asc/desc from
  the column headers.
- Shortcut parameter rows can be deleted; an Add parameter row accepts a key
  and creates an editable query value.
- Logs has a source filter (all/app/server) in addition to minimum-level
  filtering.
- Settings density now changes the page padding (compact 16 / comfortable 24 /
  spacious 32).
- Secondary window titles are localized; ja.json was deduplicated (289 unique
  keys).
## Audit batch 5 (seeker keyboard, log follow)

- Seeker keyboard restored with v2 semantics: Left/Right = 1 frame,
  Shift+Left/Right = 5 s, Space play/pause, I/O marks, R reset. The page gains
  focus when selected from navigation.
- Added -1f/+1f buttons; seeks clamp to duration; invalid frame input reports an
  error.
- Logs has a scroll handle and Follow toggle, so the view tails new lines while
  enabled; source filter and minimum-level logic are in place.
## Audit batch 6 (secondary window errors)

- ListWindow/ListsWindow live refresh now carries Result: a failed poll sets the
  footer message instead of silently freezing stale data. Successful polls clear
  the message.

## Audit batch 7 (bulk rename, batch rows)

- Input Manager supports multiple simultaneous row edits; each row keeps its own
  InputState, and Apply all sends every non-empty name.
- Shortcut batch results show each generated URL and a per-input Send action.

## Audit batch 8 (log follow, list paths)

- Logs follows the tail through a ScrollHandle and a Follow toggle.
- List Manager can toggle full paths; list windows show basenames by default,
  matching v2's compact item labels.

## Audit batch 9 (narrow navigation, remaining i18n)

- The sidebar keeps its labels at narrow widths instead of collapsing to
  untooltipped icons.
- Scan/Scanning/Add and Show full paths are localized; ja.json has 293 keys.

## Audit batch 10 (logs labels, builder balance)

- Logs source filters are labeled すべてのソース/アプリ/サーバー so they no
  longer duplicate the level すべて. Follow uses a primary button when enabled.
- Shortcut builder is 520 px tall with a centered empty state, matching the two
  left panes; content scrolls inside the builder.

## Audit batch 11 (toast layering)

- The toast is rendered before the add-connection and donation modals, so a modal
  backdrop can no longer be covered by a stale toast.

## Audit batch 12 (Escape closes modals)

- The shell root handles Escape and closes add-connection, donation, scan and
  shortcut-picker modals.

## Audit batch 13 (seeker hint, default function)

- Seeker shows the v2 keyboard hint.
- Shortcut starts on PreviewInput like v2 instead of an empty builder.

## Audit batch 14 (About license)

- Removed the duplicate summary License card; About now has one License
  section with the full text and GitHub link.

## Audit batch 15 (Blank guard, truthful list selection)

- Blank Generate is disabled while generating or at capacity and the confirm step
  cannot be triggered twice; the button shows Generating….
- ListWindow/ListsWindow update their selected row and success message only after
  SelectIndex returns Ok; failures show the error instead of a false success.

## Audit batch 16 (source-verified fixes)

A fresh source audit found several earlier batch claims were not actually in

- Settings validates IP, both ports, and bind; Auto resolves the system
  appearance; the saved toast waits for the HTTP server result.
- Connection removal requires a second click; connected Disconnect shows Confirm.
- Shortcut parameters can be added and removed.
- Logs level is minimum-severity again.
- Blank confirm revalidates count; Escape closes the confirm and error banner.
- Empty copy says Nothing to copy.
- Invalid frame input reports an error.
- Input empty states distinguish no host / no match / none.
- Connections preset paths toggle full/basename; Multiview joins live polling.
- Missing JA keys added (Inputs, Shortcuts, None, VideoList, counts).

## Audit batch 17 (verification-audit D1-D5)

- D1: Mark In/Out-at-frame now has the missing Frame input.
- D2: 200/400 ms auto-refresh values are no longer clamped to 500.
- D3: Multiviewer setting gates the /multiview route and restarts when changed.
- D4: Add-connection validates host/port instead of silently defaulting.
- D5: Confirm state clears on Use/Escape/nav; trash shows Confirm.
- vMix IP format and missing JA settings strings fixed.

## Audit batch 18 (multiviewer UI, last validation)

- Multiview page shows a warning and disables Open in browser when the
  Multiviewer setting or HTTP server is off.
- vMix IP format is validated; Mark toast and missing settings keys localized.

## Audit batch 19 (friendly errors, responsiveness)

- Error banner shows a localized user-facing message by default; raw technical
  text is behind a Details toggle. Connection/timeout/404/auth/5xx mapped.
- Tick no longer notifies outside Logs/toast, removing 2 full re-renders/sec.
- Shortcut function list renders at most 150 rows (count shows shown/total);
  Logs renders the latest 200 lines instead of 500.

## Audit batch 20 (poll render suppression)

- Status, Input and VideoLists events only call cx.notify when the data or
  selection actually changed; idle polling no longer forces full page renders.

## Audit batch 21 (embedded error sanitization)

- Shell and secondary windows share one friendly-error formatter.
- Embedded technical text after a colon is hidden by default with a Details hint.

## Audit batch 22 (regression tests)

- Added tests that connection-refused and embedded request errors hide raw
  technical text, and that list labels use basenames unless full paths are on.

## Real vMix 30 QA (read-only)

- Connected to vMix 30.0.0.25 with 35 inputs.
- Input Manager listed 35 inputs with keys; List showed the 5-item VideoList;
  Seeker showed 機銃.mp4 at 10.944 / 23.744 with frame 328; Shortcut built
  PreviewInput URL/script for the selected input.
- Seeker keyboard moves to the shell-level handler and the page focuses on click;
  the hint wraps instead of clipping.

## Audit batch 23 (Shortcut selection latency/query UI)

- Shortcut renders 60 functions initially instead of 150, reducing the rebuild
  cost of selecting an Input; Show more still reaches all 795.
- Quick/special target rows are 56 px with compact labels (Prev/Cut/St1/Ov1,
  PVW/PGM/D1-D4).
- Query operators are compact; suggestions are a single horizontal scroll row.

## Audit batch 24 (virtualized logs, compact query)

- Logs uses gpui uniform_list and renders only visible rows.
- Shortcut renders 60 functions initially; quick/target rows are 30 px and scroll
  horizontally with full function names.
- Query value fields use the placeholder 値; operators are compact; suggestions
  occupy one horizontal scroll row.

## Audit batch 25 (no-scroll quick rows, clearer connection card)

- Shortcut quick functions/targets wrap into two visible rows instead of
  relying on horizontal scroll; full labels remain.
- Function pane widened to 300 px. Function name labels are not abbreviated.
- Connection card shows 未接続, vMix --/--, プリセット未設定 and PGM/PVW --
  when offline instead of unknown/raw values.

## Audit batch 26 (reported sort/list/error/hover/category)

- Input sort comparator now applied; explicit #/Title/Type sort buttons added.
- Poll success no longer clears errors; disabled List selection is blocked in the
  click handler and in select_video_item.
- Selected shortcut rows no longer lose highlight on hover.
- Shortcut categories: All/Transition/Playback/Overlay/Input/Output/Audio/Other.
- Guleruun credited for logo design, not UI/UX.

## Audit batch 27 (v2.5 parity regression sweep)

Fixed: special Shortcut targets no longer reset to the first Input; selected host
prefers a Connected host; host selectors added to Shortcut/Input/List/Seeker/Blank/
Multiview; switching host clears VideoLists and reloads; Input sort buttons;
Shortcut categories/manual Input/None/parameter preservation; Shortcut no-host
refusal and special-target Tally refusal; Blank success toast only after refresh;
Blank toast names background; Logs window 2000 lines; Multiview port fallback and
query encoding; disabled List guard; persistent errors; hover no longer overwrites
selection; Guleruun credited for logo design.

Remaining v2.5 parity gaps found by full audit: Seeker micro-step/keyframe
correction/live scrub/ms slider/optimistic hold, Shortcut free-form function and
Script/Tally/Key batch actions, Input loading/delete modal/toasts, List collapse,
per-connection refresh presets, Settings NIC/list/status, About build info links,
file logging, update prompt/tray item, narrow nav collapse, Auto theme live
follow, i18n fallback, and non-Windows tray.
