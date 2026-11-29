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

For any phase that changes the window, also run `fero.exe` with a temporary `FERO_DATA_DIR` and compare it with the boards at 1060×700 and 480×540, in light and dark, with Tab focus visible. Passing tests does not show spacing or clipping faults.

---

## Part A: new look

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

### Phase 3: Library screen

Boards: Library, Select mode, Library states, Narrow.

- [x] Sidebar and icon rail (`src/desktop.rs`).
- [x] Toolbar, search, sort menu, column headers, rows, empty and no-match states (`src/desktop.rs`).
- [x] Animated row progress as a segmented bar filled left to right from aggregate progress (`src/desktop/motion.rs`).
- [x] Select-mode toolbar (`src/desktop/management.rs`).
- [x] Footer and graphs (`src/desktop.rs`).

**Done when:** gate passes; screenshots match; search, scrolling and selection stay responsive with 1,000 transfers.

**Result (macOS 15.8.3):** formatting, locked build, 5 desktop tests and 28 engine tests passed (2 ignored). Checked the Library against the boards at 1060×700 and 480×540 in dark and light, including native Tab focus. In a temporary 1,000-transfer library, scrolling, searching for a single match, and selecting all 1,000 visible rows stayed responsive. The manual loopback run showed live progress, rate, ETA and traffic history; Fero resumed after restart and both the download and second peer matched the source byte for byte. Local captures are in `.native/phase3-qa/shots/`.

### Phase 4: Inspector and dialogs

Boards: Library inspector, Trackers, Peers, both Add Torrent boards, Transfer Options.

- [x] Inspector tabs, Overview, Files, Peers, Trackers (desktop.rs:2160-2789). Tab icons sit beside labels and fit the panel width. Restyle the existing piece map.
- [x] Add Torrent and file review (:2932-3627).
- [x] Editor dialogs (management.rs:490-720).
- [x] The delete confirmation stays the system dialog.

**Done when:** gate passes; the magnet and `.torrent` add flows work by keyboard only; no button label wraps.

**Result (macOS 15.8.3):** formatting, locked build, 5 desktop tests and 28 engine tests passed (2 ignored). Compared the inspector and dialogs with the boards at 1060×700 and 480×540 in light and dark, with native Tab focus visible and button labels on one line. Added a two-file transfer by keyboard from both a magnet (metadata from a loopback peer) and a `.torrent` (via the macOS file picker), and verified that both were saved. Confirmed that Delete Files opens the macOS confirmation and canceled it. Local captures are in `.native/phase4-qa/shots/`.

### Phase 5: Settings

Boards: five Settings boards, Import review, Narrow Settings.

- [x] Settings menu, Downloads, Appearance, Network, Automation & startup, Import library, About (`src/desktop/settings.rs`).
- [x] Add a switch or segmented control only where a current checkbox or choice row becomes one.

**Done when:** gate passes; every setting still saves and survives relaunch; narrow Settings works.

**Result (macOS 15.8.3):** formatting, the locked build, 5 desktop tests and 28 engine tests passed (2 ignored). Captured all six Settings sections and the menu at 1060×700 and 480×540 in light and dark. Checked visible Tab focus and opened Downloads with Enter in the narrow menu in both appearances. Verified that theme, accent, row density, reduced motion and both download start preferences survived relaunch. Other settings retain their existing save handlers; automated tests cover bandwidth schedules, saved network preferences, automation and imports. Local captures are in `.native/phase5-qa/freight/shots/`.

### Phase 6: Phone page, design export and docs

- [x] Restyle `src/web_page.html` and `page()` in `web.rs`. Keep system fonts; don't loosen the content security policy.
- [x] Export the boards as static HTML into `design/mockup/` (done early, 2026-11-29; rebuild with `design/mockup/tools/render.py`).
- [x] Delete `design/fero-desktop.html` and point any links at `design/mockup/`.
- [x] Update `readme.md`, `docs/using-fero.md` (Appearance), `PLAN.md` (Desktop experience) and `docs/development.md`. Mark the old screenshots as outdated.
- [x] Link this plan from `PLAN.md`.

**Done when:** gate passes; the phone page works in a browser; no doc links to the old mockup.

**Result (macOS 15.8.3):** checked the LAN page in Chromium at 320 and 390 CSS pixels. Added a magnet and uploaded a `.torrent`, confirmed both transfers survived restart, and paused and resumed a transfer from the page. Verified that the HTTPS endpoint still requires authentication and serves the original content security policy. No docs link to the retired mockup. The 390 px capture is in `.native/phase5-qa/freight/shots/phone-390-dark.jpg`.

---

## Part B: missing features

Each box can be its own pull request. Add a Rust test for each new rule or data change.

### Phase 7: Interface only

- [ ] Sidebar categories and tags with counts and filtering; Completed filter.
- [ ] Reset transfer options.
- [ ] Import: show problems only; render only visible rows.
- [ ] Folder tree in file review.
- [ ] Seed and peer counts; total rates on the phone page.
- [ ] VPN DNS presets with a custom entry.
- [ ] 60-second graph per transfer with its peak.

### Phase 8: Background worker and storage

- [ ] **Bug, do first:** import preview misses duplicates added by hand or from a phone, and an imported torrent you removed stays "already present" (`lib.rs:246-499`, `:683-736`).
- [ ] Piece map in more transfer states; time spent fetching a magnet's file list.
- [ ] Watched folders: imported count, last import, unavailable status.
- [ ] RSS preview with a reason per item, as a separate function so import matching doesn't change.
- [ ] LAN access off without deleting settings and password.
- [ ] Re-check an import destination as soon as it changes.
- [ ] Basic "why it's stalled" text from state, peers and tracker errors.
- [ ] Restart Fero button. Save state and release `instance.lock` before the new copy starts (`main.rs:681-690`), or the new copy just exits.

### Phase 9: Torrent engine (C++, bridge, worker, interface)

- [ ] Free disk space warning (Phase 2 of "Settings and production readiness" in `PLAN.md`).
- [ ] Disk-full detection that doesn't depend on translated error text. Moving existing transfers stays deferred.
- [ ] Interface and LAN address dropdowns with connected state. Check that Windows adapter names are readable.
- [ ] Next tracker announce; DHT status; peer progress and encryption.
- [ ] Swarm availability.
- [ ] Real piece strip on every row, last. Ship only if 1,000 transfers stay responsive.

### Phase 10: System icons

- [ ] New logo for the tray, `Fero.icns`, `Fero.ico` and the phone page.
