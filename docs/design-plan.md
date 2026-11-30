# Freight design: implementation plan

Design reference: [design/mockup/](../design/mockup/README.md), an export of the 16 boards with screenshots, static HTML and tokens. It was taken from the private [Fero Desktop Design canvas](https://claude.ai/artifact/H2kv7Y7xTjcSTm8shxebne).

- **Part A (phases 0–6)** restyles what Fero already does.
- **Part B (phases 7–10)** builds the designed features Fero doesn't have yet. Start it after Part A.

## Rules for every phase

- One phase at a time. It must build, pass tests and leave the app usable before the next starts.
- No dead controls. Where a designed control has no backing yet, keep today's control, restyled.
- Keep disk and network work on the worker thread.
- Only the in-window logo changes in Part A. App, tray, `.ico` and web logos wait for Phase 10.
- Line numbers are from commit `0e00c1e` and will drift. Search by function name.

**Gate** (run at the end of every phase):

```powershell
cargo fmt --all -- --check
cargo test --locked --no-default-features
cargo test --locked --bin fero
cargo build --locked
```

For any phase that changes the window, launch the local build with a temporary `FERO_DATA_DIR`. Compare captures with the [boards](../design/mockup/README.md#boards) at their reference widths, using the same UI state and comparable data. Also check 1060×700 and 480×540 in light and dark, with Tab focus visible. Record visual acceptance separately from build and behavior checks, and document any deliberate differences.

---

## Part A: new look

The Freight comparison pass for phases 3–6 is complete on macOS 15.8.3. The locked gate passed (28 engine tests passed, 2 ignored; 5 desktop tests passed). Captures are local in `.native/part-a-qa/shots/`. The reference-width desktop captures are 1440 px wide; the display limited their height, so the longer screens were checked in sections. Windows and Linux were not rerun for this pass.

### Phase 0: Setup

- [x] Create a branch (`design/freight`). Leave the uncommitted `build.rs` change as it is.
- [x] Open an x64 VS Developer PowerShell. Set `FERO_LIBTORRENT_PREFIX` to `.native\windows-install` and `FERO_NATIVE_DEPS` to `<vcpkg>\installed\x64-windows` (vcpkg is in `.native\vcpkg`). Add both `bin` folders to `Path`. See [build instructions](development.md#build-fero-locally).
- [x] Run the gate before editing and record any failures that already exist.
- [x] Take "before" screenshots of each screen.

**Done when:** the app builds and launches, and the baseline is recorded.

**Baseline (Windows 10, rustc 1.100.0, with the uncommitted `build.rs` change):** the whole gate passed. Engine tests: 28 passed, 2 ignored (they need a manual window or a local HTTPS feed). Desktop tests: 5 passed. No existing failures.

48 screenshots and three overview sheets (`sheet-*.png`) are in `target\design-baseline\` (not tracked; `cargo clean` deletes them). They cover the empty library, transfer rows with the inspector, the Files, Peers and Trackers tabs, all six Settings pages and Add Torrent, in dark and light at 1060×700 and 480×540. Settings pages show only the first screenful. Not captured: select mode, sort menu, editor dialogs, file review and the expanded footer. Some pictures show local Windows paths with the account name; check before sharing them.

Computer use can't select a development build, so `shoot.ps1` captures only Fero's window. Settings pages and inspector tabs were opened with a temporary `FERO_SHOT` startup switch in `desktop.rs`, removed afterwards; later phases need it again to capture those screens. Sample transfers were made-up torrents imported from a temporary watched folder. `gate.ps1` reruns the checks.

### Phase 1: Colors and borderless controls

Files: `src/desktop.rs`, `src/desktop/motion.rs`, `src/desktop/settings.rs`, `src/preferences.rs`, `src/web.rs`

- [x] New light and dark surfaces and state colors: `Palette`, `Palette::new` (desktop.rs:37-134), `state_color` (:4404), `progress` (:4213), footer shadow (:2868), dialog backdrop (motion.rs:30).
- [x] Four accents change only the accent, text-on-accent and selection colors. Stored numbers stay, so no database migration: `3` Signal (default), `0` Flare, `2` Iris, `1` Tide, unknown → Signal.
- [x] Theme labels stay System, Light and Dark.
- [x] Update accent names in Settings (settings.rs:353-359) and `web.rs`, and the tests that use them. Test every stored number.
- [x] Remove resting borders from `button`, `field_box`, `settings_row`, `settings_card`. Give buttons and inputs a fill that stands out from their surface.
- [x] Keep the transparent 1px border in `control()`, search, `input` and the selected row. It draws the keyboard focus ring.
- [x] Add a fill wherever only a border showed state: unchecked box, selected row, radio, theme card, accent swatch, drag-over, error.

**Done when:** gate passes; every control is visible and focus shows on Tab; a stored `3` shows as Signal after relaunch (also check `0`, `1`, `2`).

**Result (Windows):** on the final code, formatting, the 5 desktop tests and the build passed. The first full engine run had one failure: `vpn_interface_route_downloads_through_the_bound_device` hit a wait timeout (27 passed, 1 failed, 2 ignored). The test then passed 3 times alone, and 2 more full runs passed (28 passed, 2 ignored). Phase 1 changed no engine code, so it looks intermittent; the cause was not investigated. Screenshots showed stored `3`, `0`, `1`, `2` opening as Signal, Flare, Tide, Iris. A later gate run on 2026-11-29 had a second intermittent failure: `select_files_from_torrent_and_magnet` stopped with "The system cannot find the path specified. (os error 3)". It then passed 4 times alone and in 1 full run (28 passed, 2 ignored); the cause was not investigated.

**Focus check:** done at 1060×700 in dark and light, using a temporary switch that calls the same focus step as the Tab key (not real key presses). Rings were seen in Add Torrent on the two radios, folder field, Choose Folder, Start paused, Cancel, Get File List and Close, and in the library on the sidebar toggle, first three filters, Add Torrent, search, sort and Select. Not walked: other filters, Settings, row actions, inspector, Settings pages and the 480-wide layout; check those in Phases 3-5. The magnet field's ring appeared in earlier captures only. The pane resize grip shows focus as a faint bar, as before. The selected row keeps a ring while keyboard focus is elsewhere, as before.

**Fixes made during review:** primary buttons get an outer ring with a dark gap, because a ring on their edge could not be seen in dark mode. The downloading color stays lime under every accent (Flare matched the error color, Iris the file-list color); this differs from the Appearance board, where the accent colors downloading pieces. Unticked boxes and radios were darkened to keep about 3:1 contrast.

**Visual audit ([Foundations](../design/mockup/png/Foundations.png)):** the base light and dark surfaces, ink and accent values match. Secondary surfaces, muted text, dividers and the light seeding color differ. Check those against the tokens as screens are brought into alignment, and distinguish the board's 20 px panels from its 24 px dialogs. Keep the documented focus and contrast adjustments.

**Left for later:** sidebar, footer, inspector and other inline borders belong to Phases 3-5. The LAN page got new colors only and has not been opened in a browser (Phase 6).

### Phase 2: Fonts, icons and logo

Needs downloads (ask first, with sizes): fontTools, the three fonts with their license files, `@solar-icons/static` 2.7.0.

- [x] Bricolage Grotesque (headings), Onest (interface), JetBrains Mono (numbers and paths). GPUI needs fixed-weight fonts with unique names; cut Bricolage and Onest with fontTools.
- [x] Load them in `Desktop::new` (desktop.rs:352-375). Add family-name constants. Use the mono one in rows, footer, `detail()`, counts, graphs and paths.
- [x] Remove DM Sans and Instrument Sans. Update licenses: `src/about.rs`, About in Settings, readme, license files, the About test in `web.rs`.
- [x] Add only the Solar Linear icons the app uses to `design/icons/`, and register them in `src/icons.rs`.
- [x] Replace the in-window logo with the magnet on a lime tile.

**Done when:** gate passes; no text falls back to the system font; About lists the new licenses.

**Result (Windows, 2026-11-29):** formatting, the 5 desktop tests and the build passed. The engine tests were intermittent: one run each failed on `vpn_interface_route_downloads_through_the_bound_device` and `select_files_from_torrent_and_magnet_v2`, and one run failed on at least `select_files_from_torrent_and_magnet` and its `_hybrid` variant. The last 3 full runs, including the final gate, passed (28 passed, 2 ignored). Phase 2 changed no engine code; the cause was not investigated. Tooltips were given the interface font but not hovered. The old mockup `design/fero-desktop.html` now points at removed font files; Phase 6 deletes it.

Library screenshots at 1060×700 and 480×540, dark and light, showed the three new families and the new logo. Settings, About, Add Torrent, the Files, Peers and Trackers tabs, the expanded footer and Tab focus were not captured, so "no fallback text" is checked only on the library and Overview. The inspector tabs still wrap to two lines, as in the baseline (Phase 4).

**Fonts:** cut from the `google/fonts` variable files with fontTools 4.69.1 `instantiateVariableFont`: Onest 400, 600 and 700 ("Fero Onest"); Bricolage Grotesque 700 at `opsz` 32, `wdth` 100 ("Fero Bricolage"); JetBrains Mono 400 and 700 ("Fero Mono"). Each file's name table was reduced to that family and style. The variable sources are not in the repo. The boards also use medium (500); cut it when a later phase needs it.

**Icons:** no new icons were needed, since the app still draws the same 21. Each later phase adds the ones it draws, from the downloaded package. The package, the variable font sources and `cut_fonts.py` are in `target\design-baseline\phase2-sources\` (not tracked; `cargo clean` deletes them). The new logo is `design/brand/fero-mark.svg`, an adapted Solar magnet (noted in `design/icons/ATTRIBUTION.md`); the web page keeps the old logo until Phase 10.

**Visual audit:** the desktop type families and in-window mark match the foundations. Medium (500) weights are still unbundled, and some screens use substitute icons. Check weights and icons against each screen board during its visual pass; the inspector tab icons are tracked in Phase 4.

### Phase 3: Library screen

**Status: complete.** The library uses the Freight layout and keeps the existing actions and filters (`src/desktop.rs`, `src/desktop/management.rs`, `src/desktop/motion.rs`). Phase 9 replaced the original aggregate strip with verified piece data.

- [x] **Wide library and selection** ([Main](../design/mockup/png/Main.png), [Inspect](../design/mockup/png/Inspect.png)). The active route sits above Settings. One inverse selection toolbar replaces the regular toolbar and shows selected versus matching transfers. The selected row stays single-height; its actions are in the inspector.
- [x] **Narrow library** ([Narrow](../design/mockup/png/Narrow.png)). The mark, search and Add action share a header. Filters wrap as compact chips with inverse selection. The current filters and library actions occupy additional rows compared with the sample board.
- [x] **Library states** ([States](../design/mockup/png/States.png)). Distinct empty, no-match, file drag-over and route-unavailable layouts. Empty, no-match and unavailable-route states were captured with app data. The new drag-over affordance uses the existing `.torrent` handler; a Finder drag was not replayed during this pass. Categories, tags and the Completed filter remain Phase 7.
- [x] **Rates footer** ([Main](../design/mockup/png/Main.png), [Peers](../design/mockup/png/Peers.png)). The collapsed wide footer has a sparkline; the expanded footer integrates live charts with current and peak rates, using existing library traffic history.

**Acceptance:** compared the wide and narrow library in light and dark, with native Tab focus and the collapsed and expanded footer. In a temporary 1,000-transfer library, search narrowed the list to one row and selection showed `1000 selected of 1000 matching`. The earlier loopback restart and reseed run matched the source byte for byte; its log is in `.native/phase3-qa/acceptance-retry.log`.

### Phase 4: Inspector and dialogs

**Status: complete.** The inspector and dialogs follow the Freight grouping and adapt to narrower windows (`src/desktop.rs`, `src/desktop/management.rs`).

- [x] **Overview and Files** ([Main](../design/mockup/png/Main.png), [Narrow](../design/mockup/png/Narrow.png)). Matching tab icons, compact status/progress/ETA block, metrics and action grid; a compact per-file selector retains all four priorities.
- [x] **Peers and Trackers** ([Peers](../design/mockup/png/Peers.png), [Inspect](../design/mockup/png/Inspect.png)). The peer table separates address, client, flags and rates with a compact narrow layout. Tracker rows show status and share an action bar. The stalled explanation is Phase 8; next announce, DHT status, peer progress and encryption are Phase 9.
- [x] **Add Torrent and magnet** ([AddTorrent](../design/mockup/png/AddTorrent.png), [AddMagnet](../design/mockup/png/AddMagnet.png)). Denser file review, Start paused switch, destination/error styling and a selected-file count on the primary action. The rounded footer provides a Start immediately action before fetching; the app keeps its existing timing choice and disables submission while fetching. The folder tree is Phase 7; metadata wait time is Phase 8; free space is Phase 9.
- [x] **Transfer Options** ([Options](../design/mockup/png/Options.png)). The category chooser accepts existing and new categories, tags are removable chips, and the ratio slider has a numeric field for keyboard entry, inheritance, unlimited and values above the slider range. Reset remains Phase 7.
- [x] The delete confirmation stays the system dialog.

**Acceptance:** checked the wide inspector and narrow file review, Tab focus, all four priorities, a live loopback peer, a populated tracker list and persistent ratio edits. In this pass `.torrent` and magnet reviews both showed **Add 2 files**; the magnet received its file list from a loopback peer and both downloaded files matched the source. Captured the fetching and invalid-folder states separately. The first pass also exercised both add flows entirely by keyboard and canceled the system Delete Files confirmation (`.native/phase4-qa/shots/`).

### Phase 5: Settings

**Status: complete.** Settings follows the Freight export (`1795876870-6cc0`) using real settings and existing save and validation in `src/desktop/settings.rs` and `src/desktop/management.rs`.

- [x] **Wide Settings shell** ([Downloads](../design/mockup/png/Downloads.png), [Appearance](../design/mockup/png/Appearance.png)). A small **Back to library** action, flat icon sidebar with inverse selection and live summaries, and a bounded content column. The library footer stays in the library. About uses the same shell and keeps its notices.
- [x] **Downloads** ([board](../design/mockup/png/Downloads.png)). Icon-led cards, a single folder field with **Browse…** and **Save Folder**, explanatory magnet choices, inline limits, and a striped 24-hour schedule with times and caps. Separate active download and seed limits and explicit save actions are retained. Phase 9 added the default volume’s free-space readout.
- [x] **Appearance** ([board](../design/mockup/png/Appearance.png)). **System**, **Yard · light** and **Depot · dark** keep the existing stored values. Distinct ten-cell accent previews and adjacent Row spacing and Reduce motion cards. The app keeps its Collapse sidebar preference and the Phase 1 downloading color.
- [x] **Network & remote access** ([board](../design/mockup/png/Settings.png)). A restart banner distinguishes saved and active routes above the inline **Direct / SOCKS5 / VPN** controls. LAN address, TLS and phone-access details are inline. Phases 7–9 added DNS presets, restart, the LAN toggle, interface and address pickers, and connection state.
- [x] **Automation & startup** ([board](../design/mockup/png/Automation.png)). Watched-folder paths and their existing actions, feed selection with inline URL and filters, **Preview Matches**, **Save feed**, and a Background card. Per-item decisions and watched-folder statistics/status remain Phase 8.
- [x] **Import library** ([review board](../design/mockup/png/Import.png)). The dedicated **Choose → Review → Import** layout shows the source, real duplicate and missing-file statuses, Name/Category/Destination/Status rows, folder correction, and a paused-import footer with **Back** and the selected count. **Show problems only** and rendering only visible rows remain Phase 7; duplicate detection and destination revalidation remain Phase 8.
- [x] **Narrow Settings** ([board](../design/mockup/png/NarrowSettings.png)). Category cards show summaries, chevrons and an accent tint for the current category. Detail has a **Settings** back chip beside its title. Downloads has equal-width **Browse…** and **Save Folder** actions and compact segmented choices; Save is disabled without a valid change.

**Acceptance:** compared the six Settings boards, including narrow keyboard navigation, the pending-route banner and configured HTTPS LAN access, a populated watch folder and loopback RSS preview, and import review with one duplicate and one missing-files item. The selected import was saved paused. Tide, Compact rows, Reduce motion and Keep paused persisted after relaunch.

### Phase 6: Phone page, design export and docs

**Status: complete.** The phone page uses system fonts and retains HTTPS authentication and the existing content security policy.

- [x] **Phone layout** ([Phone](../design/mockup/png/Phone.png)). Compact signed-in header, magnet defaults, secondary `.torrent` upload, state-specific transfer metadata, and a short About line with expandable notices. Refresh stays in the header. Phase 7 added totals and peer counts, and Phase 10 updated the mark.
- [x] Export the boards as static HTML into `design/mockup/` (done early, 2026-11-29; rebuild with `design/mockup/tools/render.py`).
- [x] Delete `design/fero-desktop.html` and point any links at `design/mockup/`.
- [x] Update `readme.md`, `docs/using-fero.md` (Appearance), `PLAN.md` (Desktop experience) and `docs/development.md`. Mark the old screenshots as outdated.
- [x] Link this plan from `PLAN.md`.

**Acceptance:** compared the page in Chromium at 390×844 and verified no horizontal overflow at 320 px. Added a magnet, uploaded a `.torrent` through the disclosure, and paused and resumed a transfer. HTTPS returned 401 without credentials and 200 with credentials, with the original content security policy. No docs link to the retired mockup.

---

## Part B: missing features

Each box can be its own pull request. Add a Rust test for each new rule or data change.

### Phase 7: Interface only

- [x] Sidebar categories and tags with counts and filtering; Completed filter.
- [x] Reset transfer options.
- [x] Import: show problems only; render only visible rows.
- [x] Folder tree in file review.
- [x] Seed and peer counts; total rates on the phone page.
- [x] VPN DNS presets with a custom entry.
- [x] 60-second graph per transfer with its peak.

**Sidebar behavior:** Categories and tags use saved transfer options. Counts cover the whole library and group names case-insensitively. One sidebar filter can be active alongside search. Completed uses the engine's finished flag and includes paused transfers that finished downloading.

**Transfer options and import:** Reset clears the category and tags and restores library inheritance for speed caps and the seeding goal. Save applies the reset. Import problem filtering preserves row selections and destination edits. GPUI creates visible rows and their editable fields on demand. File review keeps original file indices and selections when folders collapse or search reveals their contents.

**Network and traffic:** VPN DNS offers 10.64.0.1, Quad9, Cloudflare, numeric peers only, and custom IPv4 or IPv6 with an optional port. The inspector and phone page show connected seeds and connected peers out of known peers. The inspector keeps a rolling 60-second download peak per transfer. The phone page puts combined download and upload rates below the header so Refresh stays visible.

**Behavior verification (macOS 15.8.3):** Formatting and the locked build passed, with 14 desktop tests and 28 engine tests passing and 2 engine tests ignored by default. The desktop helper separately verified restart and byte-for-byte reseeding with a torrent file and a magnet. Desktop checks covered sidebar counts and filter activation, reset with Cancel and Save, folder collapse with a skipped file, a saved custom DNS address, and a live download peak and seed count. A 130-row import preview retained edits and selections across filtering. Skipping its three problem rows imported all 127 ready transfers paused and preserved the source profile. The LAN page returned 401 before authentication and served live counts and rates after authentication with the existing content security policy.

**Visual acceptance:** Compared the Main, Add Torrent, Transfer Options, Network, and Import views at the 1440 px reference width. Display height limited the wide captures, so longer views were checked in sections. Checked light and dark at 1060×700 and 480×540 with visible Tab focus, and the Phone board at 390×844 with no horizontal overflow down to 320 px. Categories use the shared folder icon and wrap alongside tags at narrow widths. Import keeps editable destination fields and a bounded scrolling list. DNS presets open inline. The phone page keeps Refresh and places counts on a separate line.

### Phase 8: Background worker and storage

- [x] Detect qBittorrent duplicates against active transfers, including desktop and phone additions. Removing a transfer makes it eligible for import again.
- [x] Show the piece map whenever metadata is available and show elapsed time when fetching a magnet's file list.
- [x] Show each watched folder's imported count, last import time, and unavailable status.
- [x] Report why each item matches or is skipped in RSS preview. Use the same filters for automatic import.
- [x] Turn off LAN access while retaining the address, TLS paths, and password.
- [x] Recheck edited import destinations on the worker and update each row's status.
- [x] Explain stalled transfers using transfer state, peers, and tracker errors.
- [x] Offer Restart Fero after network settings change. Checkpoint the library and release `instance.lock` before launching the replacement.

**Verification on macOS 15.8.3 (Intel):** The locked build and tests passed with 29 engine and 16 desktop tests. Two opt-in tests remain ignored by default. The desktop fixture changed an import row from missing files to unavailable and then ready as the path was edited. The imported transfer remained paused at 100% and showed a complete piece map across a settings restart. The new process listened on the saved port. Checked the no-peer explanation, magnet timer, watched-folder history and unavailable status, and per-item RSS results on the native desktop. Checked light and dark at 1060 pixels wide, and tab focus and RSS results at 480 × 542 in light. The HTTPS loopback listener closed when disabled and accepted the original password when enabled again. Requests without credentials returned 401.

### Phase 9: Torrent engine

- [x] Check free space on the worker as the destination changes. Compare the selected file size with available space without blocking Add. Show available space for the default folder in Settings.
- [x] Report disk-full errors using the native error code. Resume retries writes after space is freed. Moving existing transfers remains deferred.
- [x] Discover VPN interfaces and permitted LAN addresses with connection state. Windows displays UTF-8 adapter names and saves the routing GUID.
- [x] Show tracker announce timing, DHT status, peer progress, and connection encryption.
- [x] Show swarm availability based on pieces advertised by connected peers. The picker stops tracking availability while seeding.
- [x] Render verified pieces in each transfer row. Batch requests around the viewport so the work stays bounded as the library grows.

**Verification:** On macOS 15.8.3 (Intel), a 128 MiB selection warned on a 48 MiB HFS+ test volume. Deselecting the 112 MiB file cleared the warning. Editing through a missing folder to a folder on the system volume showed the latest result, and a magnet before metadata reported an unknown download size. The full-volume loopback test freed space, resumed, and matched the source byte for byte. The 1,000-transfer desktop fixture retained responsive scrolling and search with verified, noncontiguous strips. Across 56 viewport positions, the worker measured a 5.8 ms p95 for snapshot and piece-strip work. Checked 1060- and 480-pixel layouts in light and dark, including Tab focus in narrow Settings. The Windows runner read live adapter names, verified Unicode decoding, and compiled the icon resource. The full Windows desktop remains part of installed-release qualification.

### Phase 10: System icons

- [x] Use the Freight mark for the tray, macOS `Fero.icns`, Windows `Fero.ico`, Linux application icon, and phone page.

**Verification:** The macOS package built and its disk image passed checksum verification. The macOS tray uses a monochrome template, and Linux and Windows use the color tray asset. The Windows SDK accepted the ICO resource. The authenticated HTTPS phone page served the exact shared Freight SVG.
