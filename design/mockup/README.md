# Fero desktop design ("Freight")

An export of the "Fero Desktop Design" canvas: 16 boards, taken from version `1795876870-6cc0` on 2026-11-29.

## How to use it

1. Read [the implementation plan](../../docs/design-plan.md). It sets the order of work, what is done, and which designed features the app does not have yet.
2. Find your screen in the table below.
3. Look at `png/<Board>.png` for layout.
4. Read `screens/<Board>.html` for exact values: sizes, spacing, colors and copy are in inline styles and the `<style>` block.
5. Take shared colors, type and shape from [tokens.json](tokens.json).

| Folder | Contents |
| --- | --- |
| `png/` | One screenshot per board at 1x scale, at the frame size or taller if the content is. |
| `screens/` | Static HTML, with loops and conditions already filled in. No JavaScript. |
| `source/` | The canvas files (`.dc.html` templates and `canvas.json`). Read these for behavior the static pages leave out. |
| `tools/render.py` | Rebuilds `screens/` and `png/` from `source/`. |

## Rules for implementers

- **The app is native Rust and GPUI.** Match the look; do not copy the HTML or CSS into it. Only the phone page (`src/web_page.html`) is HTML.
- **Boards show more than the app can do.** The plan's Part B (phases 7-10) lists missing features. No dead controls: where a designed control has nothing behind it, keep today's control, restyled.
- **All data is made up:** names, paths, rates, addresses and counts. The boards also use macOS paths and shortcuts; the app runs on other platforms too.
- **A board shows one state.** For other states of an interactive board, read `renderVals()` in its source file. `onClick` handlers are removed from `screens/`.
- **Layout is not a spec for every size.** Check the app at 1060x700 and 480x540, in light and dark, with Tab focus visible.
- Files in `source/` need the canvas runtime (`support.js`), so they do not run in a browser. Read them as text.

## Boards

"Phase" is the phase in the plan that builds the screen.

| Board | Frame | Look | Shows | Phase |
| --- | --- | --- | --- | --- |
| [Foundations](screens/Foundations.html) · [png](png/Foundations.png) | 1440x1000 | Both | Colors, accents, state colors, type, piece strip, shapes, icon set | 1-2 |
| [Main](screens/Main.html) · [png](png/Main.png) | 1440x900 | Dark | Library: sidebar, toolbar, transfer rows, inspector Overview, footer | 3-4 |
| [Inspect](screens/Inspect.html) · [png](png/Inspect.png) | 1440x900 | Light | Select mode with collapsed sidebar; inspector Trackers tab | 3-4 |
| [States](screens/States.html) · [png](png/States.png) | 1440x1080 | Dark | Empty library, drag-over, no matches, route unavailable, row states, delete confirmation (the app keeps the system dialog) | 3 |
| [Narrow](screens/Narrow.html) · [png](png/Narrow.png) | 480x900 | Light | Library and Files tab in a narrow window | 3-4 |
| [Peers](screens/Peers.html) · [png](png/Peers.png) | 1440x900 | Dark | Peers tab and expanded rate graphs | 3-4 |
| [AddTorrent](screens/AddTorrent.html) · [png](png/AddTorrent.png) | 1440x900 | Dark | Add Torrent with file review, destination and free space (interactive) | 4 |
| [AddMagnet](screens/AddMagnet.html) · [png](png/AddMagnet.png) | 1440x900 | Light | Magnet waiting for its file list, with a destination error | 4 |
| [Options](screens/Options.html) · [png](png/Options.png) | 1440x900 | Light | Transfer Options dialog | 4 |
| [Downloads](screens/Downloads.html) · [png](png/Downloads.png) | 1440x1060 | Dark | Settings: save folder, add behavior, limits, bandwidth schedule | 5 |
| [Appearance](screens/Appearance.html) · [png](png/Appearance.png) | 1440x900 | Light | Settings: mode, accent, row spacing, reduce motion | 5 |
| [Settings](screens/Settings.html) · [png](png/Settings.png) | 1440x1180 | Dark | Settings: network route and LAN access (interactive) | 5 |
| [Automation](screens/Automation.html) · [png](png/Automation.png) | 1440x1180 | Light | Settings: watched folders, RSS, background and startup | 5 |
| [Import](screens/Import.html) · [png](png/Import.png) | 1440x900 | Dark | qBittorrent import, review step | 5 |
| [NarrowSettings](screens/NarrowSettings.html) · [png](png/NarrowSettings.png) | 480x900 | Light | Settings list and one page in a narrow window | 5 |
| [Phone](screens/Phone.html) · [png](png/Phone.png) | 390x844 | Dark | LAN web page on a phone. Keep system fonts and the current content security policy | 6 |

## Where the app deliberately differs

The results under each phase in the plan are the record. So far: the downloading color stays lime under every accent (the Appearance board colors it with the accent), and some control colors were adjusted for contrast and focus visibility.

## Icons and fonts

- Icons are inline [Solar Linear](https://www.npmjs.com/package/@solar-icons/static/v/2.7.0) SVGs by 480 Design, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Many carry `data-icon="name"`, which is the Solar file name. Icons drawn with `<circle>` elements and the graphs have no name.
- If the app already has an icon, it is at `design/icons/<name>.svg`. Add others there only when the app draws them. Take them from `dist/icons/linear/<name>.svg` in `@solar-icons/static@2.7.0`; ask the user before downloading it.
- `screens/` load their fonts from Google Fonts, so they need a network connection to look right. The app bundles fixed-weight files from `design/fonts/` (Onest 400, 600, 700; Bricolage Grotesque 700; JetBrains Mono 400, 700). Medium (500) is not bundled yet.

## Updating the export

The canvas is private, so only someone with access can fetch a newer version. Replace the files in `source/`, then run this with Python and Edge or Chrome installed, and update the version above:

```powershell
python design/mockup/tools/render.py
```

Edit `source/`, not `screens/` or `png/`; a render overwrites them.
