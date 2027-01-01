# TASKS

Concrete, self-contained open work items. `ROADMAP.md` says *what* to build and
why; this file says *how*, one task per commit.

Only open work lives here. Finished tasks live in git history; find a
completed task with `git log --fixed-strings --grep='(K2)'`. Section V lists
checks still awaiting a person.

**Pick a task:**
- **With a screen / clean VMs:** section V's human test compendium, `O12`
  (fresh desktop on clean Windows 10/11 VMs), `B49` (picker timings), `O11`
  (idle wake-ups), and `L1` (logged drag formats).
- **Ready features:** `C70` (M3 tray/Arrange menus), `C71a`–`C71b` (Hover
  opacity, F-32), `C72a`–`C72b` (Title bar visibility & alignment, F-28),
  `C73a`–`C73b` (Normal-space filters, F-22), `C74a`–`C74b` (Cross-space
  keyboard nav, F-23), `C75a`–`C75c` (Desktop overview map, F-47) in section C.
- **Bugs & debt (section P):** `P12a`/`P26a` (on-screen checks first), `P18`
  (harness capture), `P38` (off-thread save standby).
- **Reserved (do not start without maintainer design):** section D (`R7`,
  `R10`–`R23`), `C32` (deferred until Windows/OneDrive exposes sharing state),
  `F-94` (deferred per D40: Windows Virtual Desktops API ignores tool windows),
  and `ROADMAP.md` section 8 ideas (`Y4`, `Y8`, `Y14`).

## How to work a task

1. Use the file map and matching recipe below. Read the `ENGINEERING.md`
   sections it names (all of it before an architectural change or Win32
   work), then only the `CONTEXT.md` sections a task names.
2. One task per commit. Do not fix "nearby" things; note them under **Found
   while working** at the end of this file. Fix a wrong sentence in a doc the
   task follows or changes in the same commit (`ENGINEERING.md` section 2).
3. Line numbers drift; find code by function or type name.
4. If the code does not match the task, or the task needs a design decision it
   does not state, **stop and ask**. Do not improvise.
5. Follow existing patterns and recipes; leave code more readable within the
   task's scope. If no extension point fits, stop and ask.
6. Done means: fmt, clippy `-D warnings` (no new `#[allow]`), and tests pass
   (`ENGINEERING.md` section 1), with new tests for new logic; `CONTEXT.md`
   updated where behavior changed; `ROADMAP.md` section 7 updated where status
   changed; a `CHANGELOG.md` "Unreleased" line for user-visible changes; and
   the task's own "Done when" list.
7. Commit in the `ENGINEERING.md` style with the task id in parentheses
   (`refactor: split d2d.rs (K2)`). In the same commit, delete the task here.
   A new task takes an id that no open task in `TASKS.md` or `ROADMAP.md`
   uses; `crates/plinth-app/tests/guards/task_ids.rs` fails on a collision.
8. **[needs human]** tasks need an on-screen check you cannot do. Implement,
   list what to check in the commit body, add a row to section V, and retire
   the task as in rule 7. Run any `scripts/onscreen/` check covering part of
   it first and omit what it covers. Checks do not block unrelated tasks.

## File map

Paths are under `crates/`.

| To change... | Look in |
|--------------|---------|
| The model (spaces, items, views, the desktop layer) | `plinth-core/src/{space,view,item,desktop,desktop_layer}.rs`; title bar, tab strip, status bar, and resize edges in `space_chrome.rs` |
| A lens's list: filter, sort, ids, built on the watch worker | `plinth-core/src/lens_build.rs` (`LensBuilder`, `LensRules`), `App::sync_watches` in `app/lens.rs` |
| Rules that sort desktop files by type, name, or age | `plinth-core/src/consolidate.rs` (`ConsolidateRule`, `evaluate_rules`) |
| The desktop cleanup: what moves where | `plinth-core/src/cleanup.rs` (`CleanupPlan`, `CleanupReview`) |
| Collections: app kinds and user folders | `plinth-core/src/collections.rs` (`COLLECTIONS`), `collections/folders.rs` (`StandardFolder`), `collections/review.rs` (`CollectionReview`, `SuggestionReview`), `collections/known.rs`, `collections/known/`, `collections/titles.rs` |
| Finding a collection's apps, opening its space, preview, suggestions | `plinth-app/src/app/collections.rs` and `collections/picture.rs`, `Ui::installed_apps`, `plinth-platform/src/win32/{game_stores,steam,epic,gog}.rs` |
| Carrying out cleanup, report, and review desktop | `plinth-app/src/app/organize/` (`mod.rs`, `stage.rs`) |
| The review window | `plinth-core/src/review/` (`Review`, `ReviewChoices`, `ReviewLayout`), drawn by `win32/review_dialog/` and `render/d2d/desktop_preview.rs` |
| Item ordering, both kinds | `plinth-core/src/sort.rs` (`SortRule`) |
| A model mutation | `plinth-core/src/command/` (`Command` and dispatch in `mod.rs`; `apply_<variant>` in `space_ops.rs`, `item_ops.rs`, `lens_ops.rs`, `layer_ops.rs`, `tab_ops.rs`) |
| Tab groups | `plinth-core/src/tab_group.rs`, `tabs.rs` (`TabMembership`) |
| A lens's folder view and entries | `plinth-core/src/source.rs` (`SpaceSource`, `FolderView`, `FolderEntry`) |
| Grid, sizes, snapping | `plinth-core/src/layout.rs` (`GridSpec`, `arrange_space`), `plinth-core/src/snap.rs` (`snap_move`, `snap_resize`, `auto_gap_axes`, `measure_guides`) |
| Item positions, scroll extent, hit rects | `plinth-core/src/view_layout.rs` (`ViewLayout`, `ViewMetrics`) |
| A look setting or color | `plinth-core/src/theme.rs` (`Theme`, `Palette`, `*_RANGE`) |
| A non-look setting, config load/migrate | `plinth-config/src/schema.rs` (`WindowSettings`, `Config::migrate`) |
| Config file paths and atomic save | `plinth-config/src/store.rs` |
| Workplace policies & ADMX/ADML templates | `plinth-config/src/policy.rs`, `plinth-platform/src/win32/policy.rs`, `plinth-app/src/app/policy.rs`, `plinth-app/src/settings/policy.rs`, `packaging/policy/Plinth.admx`, `packaging/policy/en-US/Plinth.adml` |
| Layout templates | `plinth-core/src/template.rs`, `plinth-config/src/layout_template.rs`, `plinth-app/src/app/layout_templates/` (`mod.rs`, `verbs.rs`) |
| Shared-device cleanup | `plinth-core/src/shared_cleanup.rs`, `plinth-app/src/app/shared_cleanup.rs` |
| CLI flags | `plinth-app/src/cli.rs` |
| Startup before the window loop | `plinth-app/src/bootstrap.rs` |
| What happens once the window loop starts | `plinth-app/src/app/startup.rs` (`on_started`) |
| Handling an `Event` | `plinth-app/src/app.rs` (`on_event`) |
| Timer and menu ids, preset tables | `plinth-app/src/app/ids.rs` (`Timer`, `MenuId`, `*_PRESETS`, `SORT_MENU_IDS`) |
| Saving, dispatching a `Command` | `plinth-app/src/app/persist.rs` |
| Committed edits while Settings previews (`Change`) | `plinth-app/src/app/committed.rs`, over `SpaceSettings` in `plinth-core/src/space_settings.rs` |
| Undo and redo stack | `plinth-app/src/app/undo/` (`mod.rs`, `stack.rs`, `files.rs`) |
| `Effect` returned by pure decisions, carried out by `App::run` | `plinth-app/src/app/effect.rs` |
| Space look, refresh/re-flow, takeover | `plinth-app/src/app/view/` (`mod.rs`, `change.rs`, `system_look.rs`, `cache.rs`, `look.rs`, `layer.rs`) |
| Surface (space or desktop layer) lookups | `plinth-app/src/app/hit.rs` |
| Mouse, resize, hover | `plinth-app/src/app/pointer/` (`mod.rs`, `hover.rs`, `space_events.rs`) |
| Desktop lock | `plinth-app/src/app/desktop_lock.rs`, `app/desktop_lock/` (`gate.rs`, `gesture.rs`, `menu.rs`), `Command::arranges` in `plinth-core/src/command/mod.rs`, `plinth-platform/src/win32/shell_verbs.rs` |
| Privacy mode | `plinth-app/src/app/privacy.rs` (`PrivacyRuntime`, `App::is_masked`), `plinth-app/src/scene/privacy.rs` |
| Privacy drawing & capture exclusion | `plinth-platform/src/render/d2d/privacy.rs`, `plinth-platform/src/render/privacy.rs`, `plinth-platform/src/win32/screen_capture.rs` |
| Mouse wheel | `plinth-app/src/app/wheel.rs` |
| Ctrl+wheel, zoom, zoom pop-up behavior | `plinth-app/src/app/zoom.rs` |
| Drag, drag image, drag out | `plinth-app/src/app/drag.rs`, `plinth-app/src/app/drag_spaces.rs`, `plinth-app/src/app/snap.rs` |
| Right-drag lasso creation | `plinth-app/src/app/lasso.rs`, `plinth-core/src/placement.rs` (`drawn_space_rect`) |
| Clickable lens breadcrumbs | `plinth-platform/src/render/d2d/breadcrumbs.rs`, `plinth-app/src/app/lens_breadcrumbs.rs` |
| Light and dark theme pairs | `plinth-app/src/app/view/theme_pair.rs` |
| Find anything global search pop-up | `plinth-core/src/search.rs`, `plinth-app/src/app/find.rs`, `plinth-platform/src/render/find_popup.rs`, `plinth-platform/src/render/d2d/find_popup.rs`, `plinth-platform/src/win32/find_popup.rs`, `plinth-platform/src/win32/runtime/ui_find.rs` |
| Dragging Details header or dividers | `plinth-app/src/app/columns.rs` |
| Selection, arrow keys, type-to-select | `plinth-app/src/app/selection.rs` |
| Group names and membership (pure) | `plinth-app/src/grouping.rs` |
| Grouped space display order | `plinth-core/src/grouping.rs` (`Grouping`), `App::sync_grouping` in `app/view/mod.rs` |
| Inline rename | `plinth-app/src/app/rename.rs` |
| Drops, delete, prune | `plinth-app/src/app/files/` (`mod.rs`, `delete.rs`, `shortcuts.rs`) |
| Normal-space item facts refresh | `plinth-app/src/app/facts.rs`, `plinth-platform/src/fact_jobs.rs`, `IconCache::read_item_facts` in `win32/icons/` |
| Cut / copy / paste | `plinth-app/src/app/clipboard.rs` |
| Space, item, and tray menus | `plinth-app/src/app/menus/` (`mod.rs`, `space_menu.rs`, `new_space.rs`, `entries.rs`) |
| Settings window behavior | `plinth-app/src/app/settings_session/` (`mod.rs`, `apply_cancel.rs`) |
| Settings pages, fields, `field::` ids (pure) | `plinth-app/src/settings/` (`mod.rs`, `ids.rs`, `setting.rs` (`Setting`), `tables.rs`, `nav_groups.rs` (`Page`), `look_pages.rs`, `config_pages.rs`, `animation_pages.rs`, `pages.rs`, `view_fields.rs`, `fold_fields.rs`, `apply.rs`, `session.rs`) |
| Show/hide, desktop verb, start with Windows | `plinth-app/src/app/visibility.rs` |
| Update checks, downloads, automatic installs | `plinth-app/src/app/update.rs`, `app/update/flow.rs` (`Flow`), `plinth-update/src/lib.rs` |
| Model → `SpaceScene` (pure) | `plinth-app/src/scene/` (`mod.rs`, `details.rs`, `status.rs`, `chrome.rs`, `thumbnails.rs`, `privacy.rs`) |
| Test fixtures built through `Command`s | `plinth-app/src/fixtures.rs` |
| Managed store for dropped files | `plinth-app/src/storage.rs` |
| Events raised by platform | `plinth-platform/src/input.rs` |
| Menu and settings-form data types | `plinth-platform/src/ui.rs` |
| `Ui` methods, message loop | `plinth-platform/src/win32/runtime/` (`mod.rs`, `ui_spaces.rs`, `ui_input.rs`, `ui_shell.rs`, `ui_chrome.rs`) |
| Controller window | `plinth-platform/src/win32/controller.rs` |
| `WM_APP` message ids | `plinth-platform/src/win32/messages.rs` |
| Keys (spaces are never focused) | `plinth-platform/src/win32/keyboard.rs` (`fn watched_key`), `win32/key_codes.rs`, `win32/key_char.rs`, `win32/key_modes.rs`, `win32/key_modifiers.rs`, `win32/hook_thread.rs` |
| Space window procedure, DWM, shadow window | `plinth-platform/src/win32/space_window/` (`mod.rs`, `zorder.rs`, `zorder_plan.rs`, `mouse.rs`, `frame.rs`, `paint.rs`), `dwm.rs`, `shadow_window.rs`, `render/shadow.rs`, `win32/press_trace.rs` |
| Animation effects | `plinth-core/src/animation.rs`, `plinth-core/src/animation/recipe.rs`, `plinth-config/src/effect_file.rs`, `plinth-platform/src/render/transition.rs`, `render/d2d/`, `win32/space_animation.rs`, `win32/overlay.rs`, `win32/layered_overlay.rs` |
| Drawing | `plinth-platform/src/render/scene.rs`, `render/guides.rs` (`GuidesVisual`), `render/d2d/` (`mod.rs` `Painter`, `chrome.rs`, `effects.rs`, `prepared.rs` `PreparedScene`, `drag_image.rs`, `guides.rs`) |
| Live measuring guides overlay | `plinth-platform/src/win32/guide_overlay.rs`, `render/guides.rs`, `render/d2d/guides.rs` |
| Zoom pop-up window and layout | `plinth-platform/src/win32/zoom_bar.rs`, `render/zoom_bar.rs`, `render/d2d/zoom_bar.rs` |
| Settings window controls | `plinth-platform/src/win32/settings_window/` (`mod.rs`, `build.rs`, `field.rs`, `update.rs`, `nav.rs`, `paint.rs`, `commands.rs`, `preview.rs`, `preview_layout.rs`, `cards.rs`, `frame.rs`, `place.rs`, `header.rs`, `title.rs`, `scroll.rs`), `plinth-platform/src/title_scroll.rs`, `plinth-platform/src/settings_cards.rs`, `plinth-platform/src/settings_layout.rs` |
| Debug window (`--debug`) | `plinth-platform/src/win32/debug_window/` (`mod.rs`, `build.rs`, `layout.rs`, `pages.rs`, `console.rs`), `plinth-platform/src/debug_console.rs`, `plinth-app/src/debug_log.rs`, `plinth-app/src/app/debug/` |
| Color picker popup | `plinth-platform/src/win32/color_picker/` (`mod.rs`, `state.rs`, `format.rs`, `draw.rs`), `render/color_picker.rs`, `render/d2d/color_picker/` (`mod.rs`, `pen.rs`) |
| Shell: open, item menu, drag out | `plinth-platform/src/win32/shell_items.rs` |
| Shortcuts from dropped shell items, custom targets | `plinth-platform/src/win32/shortcuts.rs` |
| Installed-apps picker, cache, custom shortcut dialog | `plinth-platform/src/win32/{app_picker,app_catalog,shortcut_dialog,dialog}.rs` |
| Desktop enumeration, icons | `plinth-platform/src/win32/desktop_items.rs`, `win32/icons/` (`mod.rs`, `load.rs`, `worker.rs`), `icon_queue.rs` |
| Folder watching (lenses and Desktop) | `plinth-platform/src/win32/folder_watch/` (`mod.rs`, `worker.rs`, `folder.rs`, `timing.rs`) |
| Icon-set glyphs (SVG to pixels) | `plinth-platform/src/render/glyph.rs`, `render/d2d/glyph.rs`, `win32/glyphs.rs` |
| Takeover: hide icons, watchdog | `plinth-platform/src/win32/{desktop_icons,watchdog}.rs` |
| CI and release | `.github/workflows/{ci,release,icons}.yml`, `crates/plinth-app/build.rs` |
| File-size limit and exceptions | `crates/plinth-app/tests/guards/file_size.rs` (`ALLOWED`) |
| Repository guards | `crates/plinth-app/tests/guards/{task_ids,comment_ids,dead_pub,doc_refs,policy_admx}.rs` |

Ids (`WM_APP` messages, timers, menu ids, `field::` ids): never renumber one.
"Next free" means highest existing value plus one. `CONTEXT.md` section 6
names where each list lives and which test guards it.

### Recipe: a new global setting

1. Add the `#[serde(default)]` field with a `///` doc in `plinth-core/src/theme.rs`
   (or `plinth-config/src/schema.rs` for `WindowSettings`). For ranges, add
   `pub const <NAME>_RANGE`/`<NAME>_DEFAULT` and clamp in `Theme::clamped`.
2. In `plinth-app/src/settings/`, add a `field::` id (`ids.rs`), any option
   table (`tables.rs`), and a `Setting` row (`setting.rs`):
   - Look setting: `LOOK_SETTINGS` (`look_pages.rs`), automatically per space.
   - `Config` setting: `CONFIG_SETTINGS` (`config_pages.rs`).
   - Shared View/Sort/Fold control: `const fn` in `view_fields.rs`/`fold_fields.rs`.
   - Session-dependent fields stay hand-written (`hand_written` in `settings/mod.rs` tests).
   - Buttons add a `ButtonAction` variant (`settings/mod.rs`), `button_action`, and `App::on_settings_button`.
   Tests `field_ids_are_unique`, `every_editable_field_is_a_row_or_hand_written`,
   and `every_button_has_an_action` verify wiring.
3. Extend `settings::needs_relayout` / `needs_restyle` if Cancel must undo them.
4. For external Apply side effects, update `App::apply_settings`
   (`app/settings_session/apply_cancel.rs`) respecting D47/D50. Per-space
   previewed options go on `SpaceSettings` (`plinth-core/src/space_settings.rs`)
   with `take_changes` merging one option at a time.
5. Add serde round-trip/default tests and an `apply_field` test in
   `settings/apply.rs`. Per-space fields also test preview, concurrent menu
   edit, Cancel, Undo, and reload.

Look settings outside `Theme`/`GridSpec` go in `SpaceLook` (`from_global`,
`clamped`, `grid`). Read through `theme_for(id)`, `grid_for(id)`, and
`palette_for(id)`, never `config.theme` directly.

### Recipe: a new model change (`Command`)

1. Add a `Command` variant with `///` doc in `plinth-core/src/command/mod.rs`
   calling `self.apply_<variant>(..)` in `space_ops.rs`, `item_ops.rs`,
   `lens_ops.rs`, `layer_ops.rs`, or `tab_ops.rs` (`with_space` for one space).
   Return `NotFound`, `Rejected`, or `Applied`. Update `Desktop::touched_directly`
   (`command/touched.rs`), `Command::mutates_items`, and `Command::arranges`
   (refuse file-paired actions via `App::lock_refuses`).
2. Add tests per outcome in `command/mod.rs`.
3. Dispatch via `self.commit(ui, command, at)` (`app/persist.rs`), bare
   `self.dispatch` only for custom repaint/save, `self.dispatch_preview` for
   Settings previews, and `self.choice(..)` for menu choices matching a preview.
4. Document only rules the variant's `///` doc cannot show in `CONTEXT.md`
   section 4.

### Recipe: a new key

1. Add a `SelectionKey` variant in `plinth-platform/src/input.rs` (only
   data-carrying keys get an `Event` variant + `WM_APP` id in `win32/messages.rs`
   and `event_for` in `win32/controller.rs`).
2. In `win32/keyboard.rs`, add a `SEL_*` code, branch in `fn watched_key`
   under the right flag, `keys_for_*` test row, and `fn selection_key` arm.
3. Handle it in `App::on_selection_key` (`plinth-app/src/app.rs`).
4. Update the `ENGINEERING.md` Keys table and `README.md` Controls (plus
   `CONTEXT.md` section 8 for exact steps/ranges/edge cases).

### Recipe: a new global hotkey

1. Add a `WindowSettings` string field (default empty) in `plinth-config/src/schema.rs`.
2. Add two `field::` ids (text field + note) in `settings/ids.rs`.
3. Add a `HotkeyAction` variant and `HOTKEY_BINDINGS` row in `settings/tables.rs`.
4. Add its arm in `App::on_hotkey` (`app.rs`) and extend
   `each_action_has_one_binding` and `each_binding_stores_its_own_setting`.
5. Test conflict after another binding changes, old bindings kept, and retry.

### Recipe: a new menu entry

1. Add a `MenuId` variant (next free) and `ALL` entry in `app/ids.rs` (plus
   preset row if part of a family).
2. Wire `menu_item` in `app/menus/` (`entries.rs`, `space_menu.rs`, or `mod.rs`;
   shared tray/space entries go through `run_common_menu`).
3. Classify it in `app/desktop_lock/menu.rs`; if it arranges, check
   `App::lock_refuses` first.
4. Update `README.md` Controls (and `CONTEXT.md` section 8 for edge cases).

### Recipe: a new visual in a space

1. Add a `SpaceScene` field with `///` doc and neutral default in `render/scene.rs`.
2. Fill it in `space_scene` (and `desktop_layer_scene` if needed) in
   `plinth-app/src/scene/mod.rs` with a scene test.
3. Draw in `render/d2d/` without allocating; pre-compute in `PreparedScene`.

### Recipe: behavior on both spaces and the desktop layer

Take a `Surface`, not a `SpaceId`, and use the `surface_*` accessors in
`app/hit.rs`.

### Recipe: a view or lens change

ROADMAP D3, D17, and D18 are the spec. Views, status bar, and sort rules work
the same on every space; only folder, title, and hidden files are lens-only.

- **Tables carry the design:** `VIEW_MODES` (`settings/tables.rs`), `SORT_KEYS`,
  `DETAILS_COLUMNS`, `STATUS_BUTTONS`.
- **Derived views:** test same-count replacement/reordering using
  `Space::items_revision`. Keep paint, hit testing, and keyboard navigation aligned.
- **Explorer reference:** match Explorer at 100 % and 150 %; name measured
  96-DPI constants and shared Segoe Fluent Icons / Segoe MDL2 Assets code points.
- **Files:** atomic complete-or-not ops on visible selected items inside the
  lens folder (passing storage checks on final path). Only directories are
  browsable.
- **Crossing events:** drop stale listings (`on_lens_listing`); hold no runtime
  borrow across `transfer_files`, `pick_folder`, or `alert`; verify IDs still
  exist after awaits; commit menu edits via `dispatch`; coalesce bursts with
  `schedule_save`.
- **50,000-file budget:** arithmetic layout, format visible text only, no UI
  IO beyond listing reads. Record dated 50,000-entry timing in the commit body
  when changing `LensBuilder`, `SyncLens`, sort, filter, or grouping.
- **Untrusted config:** clamp ranges, cap lengths, drop duplicates, ignore
  unknown enum names (`#[serde(other)]`), linear patterns (no regex crate).

### Recipe: a debug control

ROADMAP D14 is the spec. Three edits: `DebugId` variant + `ALL` entry
(`app/debug/ids.rs`), `DEBUG_CONTROLS` row (`app/debug/table.rs`), and arms in
`App::debug_control` and `App::on_debug_control`.

- Call existing `App` methods/`Command`s; session-only (no config/undo).
- Confirm destructive actions via `self.debug_confirm(ui, question)`.
- Log with `tracing::info!` starting `debug:`.
- One file per section in `app/debug/`; `mod.rs` holds routing.

### Recipe: an icon set or a space-icon change

ROADMAP D16 is the spec.

- **Packs are rows:** `IconSetSpec` in `ICON_SETS`, keyed by `prefix` (never
  name Fluent outside its row).
- **Consent-gated network:** only `plinth_update::fetch_signed` from
  `IconStep::Fetch` (`Allowed` consent).
- **Saved names never change:** `<prefix>:<name>`; `assets/icons/<prefix>-names.txt`
  prevents dropping shipped names.
- **Display only outside rename:** geometry lives solely in `title_icon_rect`.
- **Off-paint rasterization** via `GlyphCache`; scene carries finished `Icon`.
- **One undo entry** via `App::record_effects` ("Change icon").

### Recipe: split a large file

`ENGINEERING.md` requires files under ~800 non-test lines, enforced by
`crates/plinth-app/tests/guards/file_size.rs` (`ALLOWED` lists exceptions).

- Pure move only: split `<name>.rs` into `<name>/mod.rs` + `mod <part>;` submodules,
  re-exporting public paths from `mod.rs`.
- Widen visibility minimally (`pub(super)`), move tests with their functions
  (unchanged), and add a one-line `//!` header to each new file.
- Delete the file's `ALLOWED` entry in `file_size.rs` and update the file map.
- Commit as `refactor: split <file> (Kn)` with unchanged test count.

### Recipe: a pack or verb

ROADMAP D46 is the spec.

- **A pack is data:** never code, scripts, shaders, executable paths, or URLs.
- **Untrusted files:** cap size before parsing, clamp values, cap lengths,
  ignore unknown keys, warn on newer `format`, fall back to defaults on unknown
  enum words, and fail wrong types. Add a hostile-file test per kind.
- **Network:** only through `plinth_update::fetch_signed`.
- **Forward compatibility:** never edit or delete shared reference files.
- **Verbs:** go through `Verb`/`VERBS` (`input.rs`), `Cli::verbs`, and
  `App::on_verb` calling existing `App` methods. Test open-window and
  `apply_without_window` paths, and verify fallback relaunch cannot repeat verbs.

---

## B. Code health

Rules for icon-picker/long-list performance work: measure release before/after
(no timing assertions in committed tests), keep exact output, and keep `unsafe`
borrows short and `// SAFETY:` comments accurate (senior review for `unsafe`).

- [ ] **B49. Measure the pickers on screen and decide (no code).**
  **[needs human]** With `./scripts/dev.ps1 -Release -Verbosity 1`: open the
  icon picker, scroll to the end, search "a", "ar", "arrow", and clear; open
  New shortcut ▸ installed apps, search "mi" and clear. Record logged timings,
  date, CPU, and display scale here. If app-picker fill exceeds the 8 ms
  budget, add a seniors-only task for a virtual (`LVS_OWNERDATA`) list keeping
  check boxes working.

## L. Adding items to spaces (ROADMAP F-50, F-53..F-55)

Every shortcut path ends in `App::create_shortcuts` (`app/files/shortcuts.rs`,
with `ShortcutSource { Shell, File, Custom }`); drops go through
`win32/drop_target.rs` and `win32/drop_plan.rs`.

- [ ] **L1. Record what each drag source offers.** **[needs human]**
  - Windows 11 observations (2026-12-16): Start → All apps and Explorer files
    worked; Calculator created a `.lnk`. Start Pinned and taskbar pins could
    not start a drag in this setup. Logged formats/effects/cursors still needed.
  - Earlier finding (2026-10-14): Element from Start showed "Move" cursor with
    its AppUserModelID in `CF_HDROP`; other Start apps lacked "Link".
  - Check (not elevated): run `./scripts/dev.ps1 -Verbosity 1` and drag onto
    a space from Start Pinned, All apps, a Store app (Calculator), a taskbar
    pin, and an Explorer file. Record allowed effects, formats, cursor, and
    result here.

## C. Features (ROADMAP M2, M3, M5-M7, M10)

### OneDrive status parity in lenses (ROADMAP M4, F-73, D49)

- [ ] **C32. OneDrive Shared status icon in lenses (Deferred 2026-12-07,
  D49; core, platform, app, render).** Paused until Windows or OneDrive
  exposes sharing state to unpackaged callers.
  - [ ] **C32b (junior, core, app).** When resumed: add orthogonal sharing
    field (`#[serde(default)]`) to `ItemFacts`, `FolderEntry`, `Item`, and
    `ItemVisual`; thread through `LensBuilder`, `SpaceScene`, tooltips
    (`app/info_tip.rs`), `sort.rs`, and `grouping.rs`, with unit tests.
  - [ ] **C32c (senior, platform, render).** After: C32b. Off-UI-thread
    sharing-status reader (zero placeholder hydration; record 50,000-entry
    timing), draw Shared glyph beside availability glyph in `render/d2d/item.rs`,
    and update `CONTEXT.md`, `README.md`, `ROADMAP.md` section 7, and
    `CHANGELOG.md`. **[needs human]** check side-by-side with Explorer at
    100 % and 150 %, light and dark.

### M3 tray & Arrange menus

- [ ] **C70 (app). Pause desktop takeover & Arrange submenu.** Expose session-only
  **Pause desktop takeover** in the tray menu (checked while paused, restores
  Explorer icons without saving config, disabled when takeover is off or locked
  by workplace policy). Add an **Arrange ▸** submenu to the tray menu and space
  `Plinth ▸` submenu (`Snap all spaces to grid`, `Auto-arrange all spaces`,
  `Fold all spaces`, `Unfold all spaces`, each in one Undo and desktop-lock
  aware), plus `Arrange items` inside a space's **Sort by** submenu (for
  unlocked normal spaces, triggering item glide). Update `CONTEXT.md`,
  `ROADMAP.md`, `README.md`, and `CHANGELOG.md`. **[needs human]** verify
  section V row.

### Hover opacity (ROADMAP M5, F-32, D63)

- [ ] **C71a (core, config, app). Hover opacity setting.** Add
  `Theme::inactive_opacity: u8` (`INACTIVE_OPACITY_RANGE = (10, 100)`, default
  `100`) with clamping, serde round-trip tests, and a **Background** page
  slider in `LOOK_SETTINGS` (global + per-space + `.plinth-theme.toml`).
- [ ] **C71b (platform, app). Smooth whole-space hover opacity.** After: C71a.
  Add `SpaceScene::rest_opacity` / `opacity_fades` and per-window `frame_clock`
  opacity fade (~150 ms in / ~250 ms out, instant with animations off). Apply
  via `ContainerVisual::SetOpacity` + `ShadowWindow` alpha on Win11 composition
  and D2D `ID2D1Layer` + `ShadowWindow` alpha on accent/hosted fallback. Keep at
  100 % while hovered, focused/selected, highlighted in Settings, dragging,
  renaming, filtering, or holding a menu. Update `CONTEXT.md`, `ROADMAP.md`,
  `README.md`, and `CHANGELOG.md`. **[needs human]** verify section V row.

### Title bar visibility & alignment (ROADMAP M5, F-28, D64)

- [ ] **C72a (core, config, app, render). Title bar visibility & right alignment.**
  Add `TitleBarVisibility::{Always, OnHover, Hidden}` (`#[serde(default)]`,
  default `Always`) to `Theme` and `TitleAlignment::Right` to `TitleAlignment`,
  wire Settings controls on `Theme & colors > Title bar`, support right-aligned
  title drawing in `render/d2d/title.rs`, and add pure effective title-bar
  height helpers on `Space` / `SpaceScene`.
- [ ] **C72b (app, platform). OnHover title reveal & Hidden 0 px layout.** After:
  C72a. Implement `OnHover` reserved-height fade-in (title hidden while idle,
  revealed on hover/focus/rename/filter/folded/grouped/lock-flash without
  shifting items) and `Hidden` 0 px collapsed layout when unfolded & ungrouped
  (space draggable from top interior margin outside items/resize edges and via
  `Alt`+drag on empty space). Update `CONTEXT.md`, `ROADMAP.md`, `README.md`,
  and `CHANGELOG.md`. **[needs human]** verify section V row.

### Include/exclude filters for normal spaces (ROADMAP M7, F-22, D65)

- [ ] **C73a (core, config). Normal-space `ItemFilter` and command.** Add
  `ItemFilter { include, exclude }` on `Space` (non-destructive, reusing
  `clamp_patterns` and `wildcard::matches`, matching displayed label or
  filename case-insensitively with zero IO), `Command::SetSpaceFilter`, and
  serde/command/matcher unit tests.
- [ ] **C73b (app, settings). Wire normal-space filter projection and UI.** After:
  C73a. Compose `ItemFilter` with `FilterProjection`, `Grouping`, `ViewLayout`,
  and inline `Ctrl+F` (hiding unmatched items from hit-testing/selection/Delete
  while keeping managed-store files intact), add a **Filter** card (`Show only`
  / `Hide`) to a normal space's **Items** page (keeping the Items preview
  complete), show `"No items match the filter"` when empty, and show the
  magnifier title icon when `Show only` is set. Update `CONTEXT.md`,
  `ROADMAP.md`, `README.md`, and `CHANGELOG.md`. **[needs human]** verify
  section V row.

### Cross-space keyboard navigation (ROADMAP M7, F-23, D66)

- [ ] **C74a (core, platform). Cross-space navigation math, hook keys, and focus ring.**
  Add pure reading-order cycle (`next_surface_cycle`) and directional spatial
  jump (`next_surface_in_dir`) helpers in `plinth-core`, new `SelectionKey`
  variants (`CycleSurfaceNext`, `CycleSurfacePrev`, `CycleTabNext`,
  `CycleTabPrev`, `JumpSurface(NavDir)`), `win32/keyboard.rs` bindings
  (`F6`/`Shift+F6`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Ctrl+Shift+Arrows` under
  `WATCH_PASTE`, never stealing plain `Tab` or `AltGr`), and a subtle
  keyboard-focus outline on `SpaceScene` / `render/d2d/`.
- [ ] **C74b (app, config, settings). Wire cross-space navigation & Focus hotkey.**
  After: C74a. Add optional global hotkey (**Focus desktop spaces**) in
  `WindowSettings` / `HOTKEY_BINDINGS`, wire `F6`/`Shift+F6` (active-page
  spaces + taken-over desktop layer), `Ctrl+Tab` (tabs or spaces),
  `Ctrl+Shift+Arrows` (spatial jump), `Enter` to unfold a folded focused space,
  and two-step `Esc` (items → space focus). Update `ENGINEERING.md` Keys table,
  `CONTEXT.md`, `ROADMAP.md`, `README.md`, and `CHANGELOG.md`. **[needs human]**
  verify section V row.

### Desktop overview map (ROADMAP M6, F-47, D67)

- [ ] **C75a (core). Pure overview map model, layout, hit-testing, and drag math.**
  Add `plinth-core/src/overview.rs` (`OverviewMap`, `OverviewMonitor`,
  `OverviewSpace`, multi-monitor projection, parked-spaces tray, per-monitor
  page pills, hit-testing, keyboard focus navigation, and drag-to-desktop-rect
  / monitor assignment mapping) with unit tests.
- [ ] **C75b (platform). Native D2D desktop overview overlay window.** After:
  C75a. Add `render/d2d/overview.rs` and `win32/overview.rs` (topmost
  never-activated D2D popup following Plinth's dark/light/accent theme,
  pointer click/drag/hover, page pills, keyboard hook routing, and `Event::Overview`
  / `Ui` overview methods).
- [ ] **C75c (app, config, settings). Wire Desktop overview map & hotkey.** After:
  C75b. Add `app/overview.rs` session state, tray **Desktop overview…** and
  `Plinth ▸` entries, configurable global hotkey (**Desktop overview**), click
  to switch page & focus/reveal space, live drag to reposition spaces across
  monitors in one Undo (respecting desktop/space lock), page-pill switching,
  and `Esc`/outside-click dismissal. Update `CONTEXT.md`, `ROADMAP.md`,
  `README.md`, and `CHANGELOG.md`. **[needs human]** verify section V row.

## T. Animations (ROADMAP D12, D13, F-33)

Read D12 first. Effects live in `EFFECTS` and kinds in `KINDS`. Pure frame
math lives in `render/`, driven per display refresh (`win32/frame_clock.rs`)
with zero paint-path allocations; window orchestration is
`win32/space_animation.rs`.

**How to add an effect:**
1. `plinth-core/src/animation.rs`: `Effect` variant + `EFFECTS` row (key is
   saved, never renamed; `.auto_edge(...)` for `Direction`; update `KINDS` if
   not `Offers::Every` and `every_effect` test).
2. `plinth-app/src/settings/tables.rs`: add a row in `EFFECT_LABELS`.
3. `plinth-platform/src/render/transition.rs`: frame `match` arm (pure math in
   `render/<effect>.rs` if non-trivial; new `Content` variant in `render/d2d/`
   or `Overlay` variant in `win32/overlay.rs` / `overlay::kind_for`).
4. Add unit tests and extend the `T8` row in section V.

- [ ] **T1. Composition backdrop spike.** **[needs human]** Run
  `cargo run -p plinth-platform --example backdrop_spike` (`Ctrl+Alt+Shift+F, G,
  M, D, T, Q`). `CompositionMaskBrush` refused host backdrop brushes; `G` uses
  80 strips and `M` uses D2D AlphaMask.
  - Confirmed (2026-10-18, Win11 build 26300): blur renders on inactive
    windows, rounded clip smooth, survives Win+D, 0.00% idle CPU, ignores
    Windows "Transparency effects" (hence accent fallback when off at startup).
  - Still to check: `F`, `G`, `M`, `D` remove blur cleanly and leave the
    background sharp; `M` smooth with no bands; Energy Saver on; 150%; Win10;
    parity vs Acrylic; idle GPU. Record findings here.

- [ ] **T22. Own-blur spike (platform).** **[needs human]** Run
  `cargo run -p plinth-platform --example own_blur_spike` (`Ctrl+Alt+Shift+F, G,
  D, L, R, T, Q`). Evaluates D2D Gaussian-blurred `IDesktopWallpaper` instead
  of Windows' host backdrop (ignores other windows behind a space).
  - Check beside Acrylic at 100 % and 150 %, light/dark, all wallpaper modes
    (fit/fill/stretch/tile/span/solid/slideshow/Spotlight), two monitors, drag
    lag/seams, and idle CPU/GPU. Record findings and update D12 (delete example
    if keeping Windows' blur).

## P. Pay down what we found while working

Pin inspection findings with a test first; keep regression tests with fixes.
Tiers: **Juniors/interns** (local, no `unsafe`/threads/hooks/user files) and
**Seniors only** (data loss, UI stalls, key input, or design left).

### Juniors and interns

- [ ] **P12a. See whether a swallowed Alt shows anything (no code).**
  **[needs human]** Windows 11 (2026-12-16): Alt+Enter briefly opened
  Properties behind the space; Alt+Left/Up navigated cleanly. Check focus cues
  on Win11 and Win10 with an item selected; if nothing shows, delete `P12`.

- [ ] **P26a. See whether content still trails its edge (no code).**
  **[needs human]** Play Roll, Fly, and Bounce from `--debug` at 100 % and
  150 % watching for content trailing the edge or a missing title frame. If
  nothing shows, delete `P26`.

### Seniors only

Paths starting with `app/` or `settings/` are relative to
`crates/plinth-app/src/`.

- [ ] **P12. Mask a swallowed Alt combination, if it matters (fix; key hook).**
  After `P12a`. If desktop focus cues show after swallowed Alt+Enter/Left/Up,
  `SendInput` down+up of unassigned `0xE8` (pure helper + test) and verify
  `hook_proc` passes injected `0xE8` through. Update `ENGINEERING.md` Keys
  table. **[needs human]** no cue; Alt+Tab/Alt+F4/rename-cancel still work.

- [ ] **P18. Make the on-screen harness explain a wallpaper capture (scripts).**
  One-off 2026-10-31 capture read wallpaper behind visible windows (did not
  reproduce in subsequent runs). If it recurs, read `P18b`'s diagnostics
  (cloaked state, lock/session, input desktop) from both maintainer and agent
  terminals. Ask before using `Windows.Graphics.Capture`.

- [ ] **P26. Stop content trailing a resizing animation's edge (fix).** After
  `P26a`. Composition surface resize lags `SetWindowPos` by 1–2 frames on
  Roll/Fly/Bounce. Moving a full-size window under a region triggers
  `WM_DPICHANGED` across monitors; design how to distinguish animation moves
  and bring to maintainer.

- [ ] **P38. Write the config off the UI thread (perf; thread).** Standby only:
  local SSD saves measured 1.75–2.46 ms (2026-12-06); `app/persist.rs` logs
  `debug` per save and `warn` >250 ms. Build a newest-wins writer thread (with
  bounded `flush_save_on_close` and error event) only if network-redirected
  AppData reports show >250 ms saves.

## D. Reserved (strong model or maintainer; do not start)

Each needs maintainer/design work first (`R`-numbered to stay distinct from
`Dx`).

- **R7. On-screen verification pass** (maintainer). Tracks section V.
- **R10. Code signing (maintainer, ROADMAP M8, D6).** `CODE_SIGNING_POLICY.md`
  and secret-gated SignPath steps in `release.yml` are ready. Remaining: apply
  to SignPath Foundation, create `binaries` and `installer` artifact configs,
  add `SIGNPATH_API_TOKEN` and `SIGNPATH_ORGANIZATION_ID` secrets, and verify a
  signed release on a clean VM.
- **R11. Windows 11 top-level context menu (ROADMAP M8).** Needs `R10`; M2
  takeover may make it unnecessary.
- **R12. Release dry run on clean machines (maintainer).** On clean Windows 10
  and 11 x64 VMs, verify per `RELEASING.md`: zip holds `plinth-watchdog.exe`
  beside `plinth.exe`; release assets (`setup.exe`, zip, `.sha256`, feed);
  extracted exe icon/version; installer targets `%LocalAppData%\Plinth.App`
  without admin prompt; uninstall removes install root, Run value, and desktop
  verb while leaving storage/config; upgrading one full release to the next
  via tray and automatic install (plus update-failure relaunch); SmartScreen
  behavior. Record findings in `CONTEXT.md` section 10.
- **R13. winget (maintainer, ROADMAP M8).** After first signed stable release:
  submit `generalchad.Plinth` manually to `microsoft/winget-pkgs`, then automate
  in `release.yml`.
- **R16. Scripting verbs as out-of-process extension point (F-59).** Before
  adding callers like Explorer "Send to" (`F-56`), review session/privilege
  limits, compatibility with older launches, and single `App::on_verb` dispatch.
  Keep native plugins out of the shell-integrated process.
- **R18. Translation design (F-60, ROADMAP M9).** Format is Fluent (`D20`).
  Settle: how platform/core strings receive translations without holding
  catalogs; DirectWrite locale in `make_format` and non-A–Z `NAME_GROUPS`;
  fallback chain and plural rules; fixed list widths in `settings_layout.rs`.
  Then split M9 into one-commit tasks.
- **R19. A space window handle instead of `unsafe fn` contracts.** Replace
  ~20 `unsafe fn` contracts in `win32/space_animation.rs` and
  `win32/space_window/` with a thread-bound safe handle created only by the
  runtime. Settle borrow enforcement, desktop-layer/dying-window handling, and
  `WM_NCDESTROY` invalidation; then split by module.
- **R20. Test the app without Win32 (design, `ENGINEERING.md` section 3).**
  Move pure UI data/math out of `plinth-platform` below Win32 (do not mock
  Win32 APIs). Trace one Settings action and one pointer event (including
  shell calls outside `Ui`, `on_settings_event`, `on_verb`, `run_post_apply`,
  `unpin_spaces`), sketch the dependency graph keeping native handles owned by
  platform (`R19`), verify a pure test target runs alone, and split into
  one-commit pure moves.
- **R21. IME text entry (design, M9).** CJK composition does not work in
  hook-driven renames or the filter bar. Prototype a temporary native edit
  control over the field vs TSF text store; settle focus acquisition (esp.
  hook-swallowed `F2`), focus return/`desktop_is_foreground`, z-order/Win+D/Peek,
  opaque styling over blur, and filter-bar `Up`/`Down`.
- **R22. Screen readers on spaces and taken-over desktop (design, M7).**
  Prototype UI Automation providers on space windows (takeover hides Explorer
  icons readers can read). Settle full-tree sourcing without hurting idle cost,
  item-id identity, privacy-mode masking, thread/re-entrancy safety, and
  read-only MVP (plus `F-23` space focus). Update `README.md` note when done.
  Settings accessibility is in [SETTINGS-UX-SPEC](SETTINGS-UX-SPEC.md) packet 7.
- **R23. Contrast themes and text size (design, M7).** Read
  `SPI_GETHIGHCONTRAST` into `SystemLook` (opaque Windows colors, no
  blur/tint/shadow, saved settings untouched) and `UISettings.TextScaleFactor`
  (verify whether Explorer desktop labels follow it). Align shared `UiColors`
  with [SETTINGS-UX-SPEC](SETTINGS-UX-SPEC.md) packet 7.

## O. On-screen checks a script can do

`scripts/onscreen/OnScreen.psm1` drives read-only checks against a scratch
config and its own backdrop (PowerShell + C# P/Invoke; never changes Windows
settings). Report branches a machine lacks (Windows 10, 150 %, transparency
off) as **not covered**, never passed.

- [ ] **O11 (measurement). Attribute idle wake-ups.** Run
  `scripts/onscreen/idle.ps1` on a quiet machine without a dev build. Record OS,
  build, sample length, CPU, switches/s, and busiest threads/stacks across
  repeated runs vs the 2026-11-23 baseline (0.0478% CPU, 28.17 switches/s, 5/s
  target) before proposing code changes.
- [ ] **O12 (verification, needs human). Check the fresh desktop.**
  **[needs human]** Run section V's Welcome, Fresh appearance, and Takeover
  default rows on clean Windows 10 and 11 x64 VMs, then upgrade with takeover
  disabled (installed build for Run entry). Record version, DPI, pass/fail, and
  uncovered branches.
- [ ] **O10. Keep a short Windows regression pass for R19 and R20.** Map
  `window_state.rs` tests and `smoke.ps1`/`shadows.ps1` to nested
  dispatch/destruction and reversed hide animation (space + shadow finish
  visible, accept input, close cleanly). Document additions in `TOOLS.md`.
  **[needs human]** keep visual reversal, mixed-DPI moves, and Explorer restart
  (disposable VM) in section V where unscripted.

## V. Human test compendium

Built, unit-tested checks awaiting a screen. Do not block development; releases
wait for rows they cover.

**Shared setup:** Use a scratch config (`./scripts/dev.ps1`), `--on-top` over a
high-contrast window for visuals, 100 % and 150 % DPI, and light and dark mode.
Use throwaway folders/VMs for anything that recycles, deletes, or installs.
- Delete a passing row and record the pass in the commit message.
- On a partial pass, trim verified steps and note the remainder in the commit.
- Replace a failure with a task in section P or a **Found while working** line.
- `(script)` / `(part script)` mark rows partially or wholly coverable by
  `scripts/onscreen/`.

**2026-12-16 Win11 baseline notes:** Takeover restored Explorer icons on exit
with no duplicate icons or blocked taskbar clicks. Two consecutive `Win+D`
presses failed to restore open windows with Plinth running (fixed since; verify
below). The scrolled Downloads lens handled menus, navigation, sizes, icons,
sorting, and double-click folding cleanly.

### Spaces, chrome & menus

| Area / ID | What to check |
|-----------|---------------|
| New space placement (script) (D10) | New space (menu, tray, desktop, hotkey) places right of top row with median gutter, wraps rows/top-left on empty monitor, never overlaps, picks pointer's monitor, scales gutter at 150 %. |
| Space menu (D59, F-14) | Top level matches D59 order with no doubled/trailing separator on space, lens, browsed lens, and tab group. `Position`, `Tabs`, `Plinth`, `Monitor`, and `Add to group` open cleanly near screen edges. Moved entries work. |
| Desktop lock: switching & symbol (D57) | `Win+Alt+L` (quick tap, L last, 2 s hold) toggles once with `type_to_filter` on and no filter opened; shows lock glyph on toggle/restart; mid-drag/rename ends cleanly keeping typed name. Symbol sits clear of title on plain, lens, tab group, filter, fold button, locked, masked, and compact-folded spaces. |
| Desktop lock: blocking, drops & menus (D57) | Locked + takeover on: drags, resize cursors, Delete, F2, Cut/Paste/Undo blocked (open/select/Copy/scroll/fold/filter/view still work); drops show "no" + lock glyph (including open right-drop menu). Menus/Explorer verbs grey arranging actions; Settings greys position/size/Lock position while look still edits. |
| Fit to contents (D23, D29) | Unlocked Details lens (menu, item menu, View page): measures full listing (incl. offscreen), widens/narrows columns + window keeping height/scroll, survives restart. Large/overflowing fit prompts (Cancel default); Continue caps to work area and scrolls; one Undo restores. Locked/non-Details lens disabled. |
| Fit icon columns & C67 (D61) | Unsized space switches across List/Small/Tiles/Details/Content/Large icons hugging items with no scrollbar/clip/empty band; List adds/removes columns dynamically; bottom-right corner switch to Details stays on screen; Undo restores view + size. Resized space keeps size until Fit to contents; Ctrl+wheel view-crossing keeps size; Settings Cancel restores. |
| Item highlight & C19 (D28) | Icon-view highlights hug icon + actual label lines (1 px gap or Custom spacing; no clip at 160 % label size); clicking strip under 1-line name selects item; check box hits work. `F2` rename spans label width in icon views (grows down on wrap), matches Explorer's edges/border/colors; note row-view differences. |
| Selection & Mouse modifiers (F-41, F-42) | Space click focuses desktop/clears selection; Ctrl/Shift click toggles/extends without prior menu/Settings use; independent check boxes match Explorer size/placement (highlight corner on spaces, icon corner on layer); rubber-band and Ctrl+A skip folded groups. |
| C33 (F-74, D42) | Ctrl+click title bars (+ marquee on takeover layer): steady accent outline, group drag snaps/guides/clamps/refuses if locked, batch Lock/Fold/Delete reverse in one Undo. |
| J11–J14 (D45 Phase 2) | Group 2/5/12 spaces (`Tabs ▸ Add to group`): one shown window, hidden tabs stay hidden through Win+D/Peek/restart/Settings edit; equal tabs then ellipsis + scroll; wheel switches (no Undo); press-drag shown tab/grip moves group, off-bar detaches (30% cap); drag space onto title bar merges with drop mark; locked bars ignore drags; `F2` renames active tab; deleting active/hidden tab updates cleanly. |
| J1-J6 (D45 Phase 1) | Per-space Tabs on Top/Bottom/Left/Right (20–120 px) on normal space & grouped lens: palette, elided labels, click/wheel switching, Details drag/scroll + `Ctrl+F`, `Fit` vs `By group`, clamping on resize/group change, Cancel restore. |
| F-35, F-66 (D21) | Mixed-DPI drag/resize: sibling edge/center, auto-gap (`= N px`), screen-margin snapping, equal-size guides; `Alt` bypasses; aligned edge ignores whole-cell fit until past half row; guides vanish during tab-merge hover/release/Esc/capture loss; both toggles on Moving & resizing. |
| C11, P7 (D22) | `fit_to_grid` on: icon views fit icon cells, Small/List/Tiles fit own cells, Details/Content fit rows only (width at `snap`), header/status bar unclipped, half-row dead zone, min size 1 whole row. Off: free drag at `snap`. |
| C12, P6, W48, B28c, B30 | Item menu `Fit to contents` (absent on desktop items, greyed when locked/fitted); grouped Details/List fit shrinks when group folded; lock/fold/sort/fit repaint immediately and survive restart; overlapping spaces with different icon sizes sort on their own grid. |
| C54 (F-96) | Shake unlocked normal space by title bar while dragging to Arrange; one `Ctrl+Z` undoes move + tidy. Locked, folded, and lens unaffected. |
| C40 (F-81, D44) | `Match Explorer` / `Single-click` / `Double-click` on spaces + desktop layer: hover selects after system delay with underline + hand cursor, single-click opens once, drag/marquee/Ctrl-Shift/rename still work. |
| Display, F13, F15, F-57 (F-25, F-43) | NTFS compressed/encrypted colors, info tips, jumbo icons, mixed-DPI scaling (compare Match Explorer spaces and desktop layer icons beside Explorer's desktop at 125 % and 150 %, and Ctrl+wheel per-space zoom from Match Explorer at 125 %/150 %). `Ctrl+wheel` zooms 16–256 px (Match Explorer vs Custom vs per-space custom). Icon-size slider keeps space size until Fit (Cancel restores). Zoom pop-up in light mode, Blur/Solid/Clear, and 150 % (`Medium` = 100 %). |
| C59 (D52) | Focused space beats hovered space/desktop for `Ctrl+wheel` / `Ctrl++/-/0`; 16–256 px + thumbnails, crosses 16 px <-> `Small..Content` (toggleable in Zoom & filtering), `Ctrl+0` resets without detaching `SpaceLook`; space-anchored zoom bar with elided title vs compact top-center desktop bar. |
| P8, Explorer `SHELLSTATEA` | Label size 160 % across Small/List/Details/Tiles/Content (normal & compact) without clipping. Toggling Explorer's compressed/encrypted color & hidden protected OS files matches under Match Explorer. |
| R3, B23, R17 (regression) | Shortcut overlays, hover/click/wheel/right-click, tray, Settings/dark colors, color picker, key routing (`Ctrl+Plus/Minus/0`), zoom pop-up hide/hover hold unchanged. |

### Lenses, views & OneDrive

| Area / ID | What to check |
|-----------|---------------|
| W8, W9, W27, Lens path box | Scopes pane kind glyphs aligned; lens title shows folder icon (generic if missing, magnifier if filtered per `J16`), F2 box starts after icon; hover title tips displayed path (or unavailable reason), cleared by F2; Settings Folder path box scrolls horizontally and keeps unavailable note separate. |
| W11–W13, W15, W28, W39, W47 | Title modes (folder/profile/full/custom); View ▸ sizes + Explorer column widths (Extra large capped at 256 px at 150 %); `Ctrl+Shift+1..3` (and Explorer unaffected); Keep sorted (greyed on lens); File name extensions (`Automatic`/`Show`/`Hide`, F2 selects stem); Ctrl+wheel steps views (no pop-up); sort/status bar preserved across view changes. |
| W16, W17, P16e | Small icons (wrapping) & List (vertical columns, sideways scroll) hit-testing, marquee, arrows, F2, drag-out, reorder. List auto-sizes column width from short (<200 px) to ~791 px cap (elides past it), updates live on edits/font/extension toggles, empty=200 px, drags narrower smoothly with sideways scroll. |
| W18, W19, W21, W22, W23, W33 | Details/Tiles/Content beside Explorer (100 % & 150 %, light & dark): alignment, header sort/sticky, status bar counts/totals/buttons, New lenses defaults, Compact view measurements vs Explorer (`COMPACT_CELLS`/`NORMAL_CELLS` in `view_layout.rs`, no clipping). |
| File & folder sizes (D17) | Lens with 0 B to multi-GiB files + subfolders indexed by Everything 1.5: adaptive units/precision match Everything, follow Size column move, clear scroll bar; without Everything running, folder sizes stay blank while file sizes show. |
| W30–W32, P15c–P15f, P16c | Details header menu (Name locked, survives restart, Undo); divider drag live resize + Esc + 50k-file smoothness + overflow sideways scroll; header drag reorder with drop mark + click-to-sort; Shift+wheel/tilt wheel sideways scroll keeping header/rows/check boxes aligned (`F2` scrolls back); `Size all columns to fit` (one Undo). |
| List views edge to edge & Scroll bars | Details/Tiles/Content flush to edges (List keeps small margin ignoring Custom padding); scroll bar equal end gaps, Details vertical/horizontal bars never touch; auto-hide scroll bar reveals on hover/focus without flicker; Width/Ends/Color/Opacity preview live & Cancel; thumb drag + track paging (hand cursor, no item/resize hit). |
| W37, W38 (F-65) | Group by menu/View/Lenses match Explorer names/order (check non-Sunday locale); header click folds/unfolds; Ctrl+A/Delete/marquee/arrows skip folded items; drag reorder refused; 50k-file lens grouped by Type scrolls smoothly. |
| W42, W43, C34a, C34 (F-64, F-75) | Browse subfolders in place (`Root › Sub`, left-elided, ops target subfolder, missing subfolder/junction unavailable, `F2` edits nickname); Back button, Backspace, Alt+Left/Up, mouse back; `Go to lens folder` menu item; clickable/droppable breadcrumb segments + `…` root jump without folding. |
| W35, Smart lenses (F-22, D30) | `Show only` (files) / `Hide` (files + folders) wildcards with 50k-file responsiveness, Cancel/restart. `Modified` window + `Show at most` (both files & folders), hourly aging refresh, hand-edited `limit = 37`. |
| W45, C23, C20, Lens menus | Folder rename at 150 % shows plain-text `"Folder moved:"` notice (~3 s) on all backdrops; check legibility over dense items. Missing/offline share/disconnected drive show stock icons & specific wording (`"Folder not found"` / `"Network location not available"`). Scrolled Details lens title/status/header/row right-clicks open the right menus. |
| J15, J16 (F-102) | `New filter tab` presets + `Custom…` (focuses `Show only` in Settings); magnifier icon replaces folder icon when `Show only` set (unless custom icon or missing folder; MDL2 fallback on Win10). |
| C18, P56, C31, C35 (D31, F-73, F-76) | OneDrive lens beside Explorer: auto-adds `Status` on new lens only, online-only/available/always-available icons & tooltips match Explorer without hydrating placeholders (incl. opened folders); compare 72 px width & Fluent colors. Inline glyphs in non-Details views match Explorer; `Show sync status` toggles them live (greyed on local lens). |
| C47 (F-88) | Newly arrived lens item: fading corner dot while unfolded; `Title · N new` on folded title (compact pill widens) & hidden tab label; deleting unseen item decrements count; unfolding clears count & shows dot; instant clear with Windows animations off. |
| B37, B33, B41 (perf) | 50,000-file lens (ungrouped & grouped by Type): add files, sort, toggle hidden, filter, Cancel sort, lock, change folder/Exit during refresh without hitch or stray list. Thousands of images scroll cleanly with progressive icons (no generic flash on rewrite; dead share keeps other spaces responsive). Settings Items page opens cleanly on 50k lens. |
| C60c (F-105, D3) | In isolated storage (`./scripts/dev.ps1 -Isolated`), edit a disposable shortcut's target/icon and delete another while running: space updates without restart and removes the deleted one (takeover on & off). |
| Offline items & P13d (D3) | Unplugged USB stick / dead share items stay listed with generic icon while deleted stored file disappears on restart; deleting another item keeps offline ones. Startup refreshes edited facts (`Size`/`Date created`/Keep sorted) without stalling or breaking Undo. |

### Takeover, desktop layer & z-order

| Area / ID | What to check |
|-----------|---------------|
| Takeover default & I9 (D8, F-01) | Clean Windows profile with no config: items appear once, taskbar clicks work, Exit restores Explorer; clearing takeover restores immediately & persists; upgrade with it off preserves opt-out. Sleep/wake (+ Debug simulator) restores z-order, keeps icons hidden, and keeps taskbars clickable. |
| Show Desktop restoration & Win+D/Peek | Takeover on & off: double `Win+D` and taskbar button show zero flicker and restore normal apps on second press; `Alt+Enter` opens above space; Aero Peek (`Win+,`) excludes spaces/shadows; `Win+M`, Explorer restart, opening Settings during Show Desktop, and fullscreen/RDP unaffected. |
| Restack breaker | Borderless fullscreen game + `Win+D`: if flickering starts, breaker halts within ~5 s with one non-focus-stealing notification (respects DND), settles on switch after 30 s, no repeat alert same session; startup/show-hide never trip it. |
| Spaces above the layer, Hosted order, Taskbar repair | Takeover on: after `Win+D`, task switch, hide/show, spaces stay interactive and accept drags. `--placement desktop-*` keeps spaces above layer on enabling takeover & restart. Watch `--debug` for `"a taskbar was under the desktop layer"` during games/video/monitors (log foreground window in `CONTEXT.md` section 10). |
| Desktop menu, Combined menu, Menu at click, C9, P31 | Takeover on: Plinth entries above Explorer's (no black icon backgrounds or duplicates; Undo/Redo first when available; elevated fallback shows masked icons & clean separators; Menu/Shift+F10 work). Auto-arrange off: Paste/New land at click point. Takeover off (real config): `New space`, `Plinth Settings`, `Show Plinth spaces` work and clear on Exit. Exiting `dev.ps1` leaves installed build's entries intact. |
| New on desktop, Layer rename, Layer presses | Takeover on: New Folder/Text Document open inline rename (`New folder (2)` too; Paste/Refresh don't); F2/slow click/Rename work with `Ctrl+Z` in Explorer. Ctrl/Shift click, empty click clears, app click keeps selection, click during rename commits (top-level & `--placement desktop-*`). |
| Desktop drop, C15, C16 (D7, D27) | Takeover on: dragging Start/Store/Explorer/loose/space items onto empty desktop opens new space at drop point (nudged clear of spaces & taskbar; Cancel drops nothing). Right-drag lasso on takeover (`C15`) and Explorer (`C16`, incl. negative monitor coords): menu opens with New space / New lens / with N items, respects `fit_to_grid` & desktop lock, one Undo; plain right-click unchanged. |
| F-40 on Windows 10 | Win10 desktop View menu offers only Large/Medium/Small icons, and Small icons keeps labels below. |
| P71 (F-01) | Takeover on: adding/removing a shortcut in `C:\Users\Public\Desktop` updates the layer promptly without touching other icons. |

### Drag, drop, clipboard, rename & undo

| Area / ID | What to check |
|-----------|---------------|
| L2, C21a, C21b, G5a–G5c, Right-drop greying | Non-elevated (`-Verbosity 1`): Start Pinned/All apps/Store/taskbar/Explorer plain/Shift/Alt/cross-drive/lens→space drags (plain file = link + keep original, `.lnk` = move/copy, space→space = move). Right-drag out shows translucent drag image & shell menu; right-drop on space/lens greys unsupported items (copy-only share greys Move; lens greys Show here). Paste (Copy & Cut from Explorer) keeps originals in normal space; space→space Cut moves, Copy duplicates. |
| L5, L6, New shortcuts, Drag & drop | `Paste shortcut` works (grey when empty); `Add files…` on lenses only (normal space has New shortcut only). All shortcut creation paths leave no `~plinth-*` temp file in lenses, handle clashes ` (2)`, and undo cleanly. Move/copy/link cursors, no `- Copy` on desktop drag-out, drag image & in-space ghost. |
| Selection menu & Properties (D53) | Ctrl+click mixed selection -> right-click / Alt+Enter / Menu / Shift+F10 opens shell menu & merged Properties for all items (check `attrib`, mixed flags, Copy/Delete); independent ticks follow ticked set; record cross-folder behavior (User + Public Desktop). |
| Clipboard, rename, P2, P25, P37, P46 | Cut ghosting clears when another app copies; F2 rename clears item/title info tip. Dropping items past monitor bottom stops & scrolls (Undo). Duplicate `.lnk` names both kept; delete space with clash returns `name (2)`. Shell conflict/progress/error windows open in front of maximized Explorer and `--on-top` spaces (also check Win10 class name). |
| P66 (AltGr), P67 (dead keys), P68/P69 (text clipboard) | Polish/German/US layouts: AltGr types chars (never cancels rename or triggers item shortcuts); Alt+Tab/Win+D/right-Alt still cancel. German dead keys (`^`+e/k/double/Space/Shift+E/Esc) match Notepad and never leak across apps. During rename/filter, Ctrl+C/X/V/Insert edit text (first line only, ignored for copied files) and Ctrl+Z never touches desktop items. |
| F1–F5, G1, G3 | F2 (title vs item), Alt+Enter (Settings vs Properties), Enter, Esc (clears selection, closes menu), Delete/Shift+Delete (incl. loose desktop icons). Type-to-select, Home/End/PageUp/PageDown, arrows/Shift/Ctrl focus rect. |
| U3–U7, C51, W44, P10 | Undo/Redo in space/tray menus (single entry for 1, newest-first submenu for multiple; single-step on desktop menu; greyed when locked); `Ctrl+Z`/`Ctrl+Y` (no conflict with Explorer when desktop focused); undo partial failure/stale alert names skipped action; undo/redo file drops, space delete, recycle/restore (incl. emptied bin error), lens view/sort/folder/new-lens. |

### Visibility, Quick-hide, Peek, fold & Privacy

| Area / ID | What to check |
|-----------|---------------|
| C36c (D35) | Quick-hide (tray + hotkey, takeover on & off): hides spaces + loose icons (unless `Keep loose icons visible` or per-space `Keep visible in Quick-hide`); `Hide spaces` hides spaces only; Peek reveals spaces without flashing icons; Exit/Crash restores Explorer icons; concurrent Settings Preview + menu edit isolates Cancel/Undo. |
| C36d (F-11, D35) | Auto-hide after idle (e.g. 10 s): hides non-exempt spaces + icons; restore restarts countdown; activity resets; Settings/menu/rename/filter/Peek pause it; setting `0` restores auto-hidden (not manual Quick-hide). |
| C36e (F-10) | Empty-desktop double-click toggles Quick-hide (takeover on & off); double-clicking icons opens them; double-clicking inside a space does nothing. |
| C24, C56 (D32) | Peek hotkey + tray (`Esc`/outside-click/launch/drag-out dismiss; keeps taskbars clickable; hidden spaces use Startup In/Out; `--on-top` preserved). Opt-in `Win+Space` overrides input switcher and leaves inline rename alone. |
| C48 (F-89) | `Hide spaces while presenting` hides/restores around fullscreen presentations/games; disabling while presenting restores immediately. |
| C37 (D36) | Fold open modes (`Manual`/`Hover` delay/`Click`), idle auto-fold, drag-over unfold (~400 ms), 400 ms leave grace (paused by menu/rename/filter/drag), `Unfold (keep open)`, compact folded bar (`Left`/`Center`/`Right` anchors, rename expands), `fold_button` (`On hover`/`Always`/`Hidden`). |
| C25d, Privacy choices (D34) | Privacy mode blurs icons (D2D / non-composition fallback) and draws word bars for labels/details/groups/optional titles (no letter leak, tips suppressed); hover/menu/rename/arrows reveal (400 ms grace); global toggle (tray/hotkey/Settings) skips desktop layer, survives Cancel, resets on restart; Magic lamp keeps content masked. `Hide from screen capture` hides space/shadow/overlays from `Win+Shift+S`/PrintScreen/OBS. |
| C30, P61, P63 (D33) | `Ctrl+F` filter bar (narrow/wide/tab group/50k lens/all views, no vertical shift, `M of N items`, `Down`/`Up`/`Enter`/`Esc`/`×`, hides during `F2`, Notepad `Ctrl+F` untouched, `Type to filter` toggle). Renaming filtered match outside Plinth keeps count/clicks/Enter synced (`P61`). `--verb hide` / Quick-hide releases filter input while preserving query (`P63`). |

### Appearance, themes, shadows, scroll bars & icons

| Area / ID | What to check |
|-----------|---------------|
| Drawn shadows, No DWM shadow (D15) | 100 % & 150 %, Acrylic/Blur/Solid: soft shadow with no box/ghost; transparency off (Solid 16 px drawn vs 4/8 px DWM); Win10 always drawn; desktop-hosted casts none; Roll/Fly/Bounce/CRT follow rect, Fade/Dissolve/Gradient/Pixelate/Burn fade cleanly; Settings preview/Cancel + Debug outline/hide/settings box. |
| Painted border, Border settings | Border thickness 1–8 px, white dark / black light (or Accent / Custom), opacity, fades/burns/dissolves cleanly, off hides border, Win10 square, zoom pop-up unchanged, selection accent independent. |
| C38, Mica theme switch (D37) | Acrylic (frosted grain) vs Blur (clean) vs Mica (wallpaper-only blur, tracks drag/wallpaper modes/multi-monitor, 16/24 px corners, shadows, solid fallback when transparency off). Switching Acrylic -> Adwaita Dark -> Paper Light updates immediately without stale frame. |
| C39, C50 (F-80, F-91, D37) | Icon tint (solid shades + per-monitor wallpaper average; thumbnails/title icons/desktop layer untinted; strength slider, drag image, per-space override). Wallpaper tint (tracks drag/resize/wallpaper change/solid/light-dark contrast/transparency off; menu custom tint disables it). |
| Windows OS-era themes (D55) | All `BUILTIN_THEMES` ahead of user files (default Win11; accent-adaptive vs fixed presets; Vista Aero glass, XP Luna/Frutiger, Win95–98 raised 3D + flush classic scroll bars + navy selection; modern presets); mixed spaces render simultaneously while Settings/Debug/menus stay Fluent; Cancel reverts fonts/height/animations; `--verb apply-theme "Windows 95-98"`. |
| C2, C3, C5, C6, P70 | Windows accent live updates (incl. slideshow without flicker). Settings/menus dark/light override. Item presets (`Match Explorer`, `Custom`, `Compact`, `Spacious`) seed/grey correctly. Menu opacity/tint edits preserve custom space fonts (incl. with Settings open on another space, then Cancel). |
| Space icons, consent, S5, S9–S12, C22 | Cached icons match title/dark-light/all backdrops (no-op without cache). No signing key = no prompt/download; welcome/new-space never steal focus with prompt; consent dialog names set/author/license (Esc/Enter/close save Never); `icons-fluent-r1` publish check (`S5`). Desktop rename icon button vs Settings header double-click + inline rename (`S9`–`S12`). `Suggest icons` batch + single Undo (`C22`). |
| B44, B47, B48, B50 (icon picker) | Release `-Verbosity 1`: fast open, smooth rapid scroll, instant per-key search (`"arrow"`), cached repeat search adds zero `"drew icons"` count, no mismatched glyphs across sets/DPI/dark-light, clean close mid-scroll. |
| P22, P72, App picker check marks, P45 | Installed-apps picker opens cleanly after background refresh, newly installed/uninstalled Start-menu and Store apps appear/vanish (~10 s; note if slower), check marks persist across searches (light/dark, 100 %/150 %). Color picker hex/RGB/HSL/drag/eyedropper/arrows/Esc. |
| Window icons | Settings, `--debug` (amber bug badge), and tray icons sharp at 100 %/150 %, taskbar/Alt+Tab/title bar, and across DPI moves. |

### Animations

| Area / ID | What to check |
|-----------|---------------|
| T4, T6, T15 (D12) | Animations page layout (greyed unused controls, `"Same as startup"`, `"All at once"`, Windows switch live toggle + Settings link button, Cancel); legacy config migration; painting unchanged across backdrops/layer/desktop-hosted. |
| T8, T9, T10, T11, T16 (D12, D13) | Every Startup/Delete/Fold effect across backdrops at 100 %/150 % & ¼× speed: no flash/old frame, mid-way reversal, Fly clipped to monitor, drops refused while hiding, stagger reading order (startup) / reverse (exit within ~2 s, second Exit instant, shutdown unblocked), Win animations off instant, Debug override works. |
| CRT flash, T19 (Bounce), T20 (Scroll) | CRT white flash crisp at 250 ms & ¼× (no lingering white). Bounce 2 rebounds, clipped to monitor, shadow returns when settled. Scroll shaded cylinder unrolls/reverses smoothly. |
| Magic lamp frame pacing & T21 (D12) | Release at 60 Hz & 144 Hz, 100 %/150 %: crisp cosine S-curves (compact pill anchored Left/Center/Right vs full-width ~24% waist vs Delete/Hide/Show into tray icon), no flicker/staircase/shimmer/corner notches/leftover blur or overlay; intact blur during travel; smooth reversal. |
| T14 (Black hole), Flames follow, Frame clock | Black hole spirals into center disk with no ghost shadow (Fade fallback on Win10/accent). Burn flames follow live move/resize. Smooth at 60/144 Hz & mixed refresh, idle frame clock thread quiet, lock/unlock mid-animation recovers. |
| T12, T13, Flat material, P51, Blank startup | Composition log & parity (Win10/transparency-off keep accent fallback, idle GPU unchanged); no dark box/outline flash while fading; no new D2D errors (`-v`); 10× startups with `--debug` + Roll stagger never leave blank blur-only space. |
| T17–T48, B54 (Burn) | Burn on Startup/Delete (all backdrops, 100 %/150 %/200 %): uneven Dijkstra spread + holes, turbulent flames (under other apps unless `--on-top`), glowing curling char edge, flickering paper light, flaring sparks, tumbling ash, leaning smoke plume, soft halo, Detail/seed variation, reversible edge, 0.5 s pace at 250 ms, no leftover window/pixels, multi-space burn stays synchronized. |
| T40 (Effect packs) | Copy `assets/effects/pixel-sweep.plinth-effect.toml` and `assets/effects/bouncy-roll.plinth-effect.toml` into the profile's `effects` folder: both appear in Startup/Delete (and Debug), only `Bouncy roll` appears in Fold, Detail/Direction enable as used, each plays in, plays out, and reverses mid-play cleanly at 100 %/150 % and ¼× speed; deleting a selected file logs a warning and falls back to Fade (or Roll on Fold). |
| T45 (Smoke, debug-only) | Choose Smoke from `--debug`'s Animation settings box (verify Settings leaves it out unless already chosen) and play Startup/Delete across backdrops at 100 %/150 % and ¼× speed: the space sublimates into tinted plumes rising past its frame under other apps (above `--on-top` spaces), title and items fly on the current and land in place with no blink or doubling on show handoff, Detail varies the plumes, mid-play reversal retraces the same wisps, no overlay window lingers after completion/delete/quit, and desktop-hosted spaces smoke without the overlay. |
| T32 (GPU flames) | On Windows 11 with composition active (100 %/150 % and ¼× speed, all backdrops, multi-space burn): Burn flames render smoothly with soft bloom halo, exact smoke → flames → ash order, live drag/retarget tracking, proper z-order below other apps (and above `--on-top` spaces), and click-through verified by `scripts/zorder.ps1`; verify CPU fallback still renders identically on Windows 10 or with Transparency effects off. |
| T33 (Heat haze) | On Windows 11 composition spaces at 100 %/150 % and ¼× speed: during Burn, icons and labels shimmer smoothly in a band strongest ~20 px above the glowing edge and completely still past ~60 px (and at rest); verify zero distortion on Windows 10 or with Transparency effects off. |
| T49 (Item glide, F-95) | Sort a space or lens (Name/Date/Type/Size, ascending/descending), run Arrange (and Shake to tidy), and add/rename/delete files inside a live lens at 100 %/150 % across icon, List, Details, Tiles, and Content views: verify moved items glide smoothly without flicker, added items fade/scale in, deleted items crumple away, hovering or re-sorting mid-glide never snaps or jumps, scrolling/resizing/switching views stays instant, and turning Windows' Animation effects off disables gliding. |

### Settings window & packs

| Area / ID | What to check |
|-----------|---------------|
| G1–G5, G9, G10–G14, Settings regroup/tidying/pane refresh | Fading highlight; grouped cards + hairlines + dark scroll bars (incl. dropdown lists); long header tip; scrolling tall pages (Tab auto-scroll, wheel steps closed dropdown, slides page over slider); resizable/adaptive layout + DPI move; Settings regroup & Behavior overrides (independent Apply/Cancel/Follow All spaces); immediate scope switching (no stale categories); Font pages (space roles only + Debug session fonts + pseudo-locale); lazy unvisited pages & `Ctrl+F` search open cleanly/themed. |
| Rename & UI dialog polish | Title rename box matches filter bar (lone/iconless tab, `IBeam`, scroll); clean consent asks before picker; Add apps Fluent checkboxes + row click; Icon picker buttons; Custom shortcut/Debug cards; dark/light `InfoTip` & modal dialogs (`confirm`/`choose`/`alert`). |
| P48 (Settings header keyboard) | On a space scope (light/dark, 100 %/150 %): Tab reaches the header icon slot and space title with crisp focus rects (skipped on non-renamable shared scopes); Enter/Space on icon opens the icon picker; Enter/F2 on title starts rename, and Esc cancels while keeping focus on the title. |
| P53 (Settings scope click) | With Settings open, create and delete lenses and rename a lens title while switching rapidly between Plinth, All spaces, normal spaces, and lenses (including clicking All spaces directly out of an open header rename edit): verify the clicked scope always updates the categories rail, header, and visible page at once. |
| P17 (Shortcuts preview keyboard) | On a space's Items page (light/dark, 100 %/150 %): Tab focuses the Shortcuts preview with a focus rect on the active tile; Left/Right/Up/Down move between items and the `+` tile (scrolling off-screen tiles into view); `Delete` removes the focused item; `Enter` on `+` opens the New shortcut menu anchored to it; Tab/Esc still navigate/close the dialog. |
| C7, P59a, P59b (hotkeys & save safety) | Hotkey bind/clear/conflict/swap validation. Save failure (read-only/locked config) keeps Settings open with editable draft, preserves old hotkey & Run/takeover state; Cancel reverts; releasing file then OK commits once. |
| C8, C10c, N4c, C49, Pack dialogs | New space defaults (`List`, status bar, lock, icon). Theme save/load (`themes\` folder, broken/oversized error, overwrite confirm). Color scheme save/load (`.plinth-colors.toml`, colors only, Cancel). Light/dark theme pair auto-switches on Windows theme change. Backup dialogs default to `backups\`. |
| C57b, C57c (D50) | Settings Export/Import/Reset card (stages preview, concurrent drop preserved across Cancel, `.bak` before Apply, confirms Run/takeover changes, excludes update timestamps, invalid/clamped file handling). `--verb export-settings` / `import-settings` (keeps Run/takeover unchanged, stages if Settings open, missing file exits 1, cold start works). |
| C42 (F-83, D48) | Set test values under `HKCU\SOFTWARE\Policies\Plinth` (and verify `HKLM` overrides `HKCU`), broadcast/run `gpupdate`: Settings rows grey with `"Set by your organization"` and show effective values while `plinth.toml` keeps user values; `LockSpaces=1` locks arrangement/delete/rename and greys tray `Lock desktop`; `DisableSettings=1` closes and blocks Settings; import `packaging/policy/Plinth.admx` and `en-US/Plinth.adml` into Local Group Policy Editor (`gpedit.msc`) cleanly. |
| C43 (F-84, D48) | Export a desktop with `--verb export-layout` (verifying `{Documents}`/`{Downloads}`/`{OneDrive}`/`%USERPROFILE%` tokens and no store items); deploy via `LayoutTemplatePath` (local and read-only UNC share) in `Locked`, `Flexible`, and `Unlocked` modes: verify user spaces stay intact, `Locked` refuses move/resize/delete/rename/re-point with lock flash and greyed menu/Settings rows, `Flexible` allows moving/resizing while blocking delete/re-point/drops into template normal spaces and preserving arrangement on revision bump, disconnecting the UNC share keeps the last good cached copy without stalling startup, removing the policy unlocks immediately, and `--verb apply-layout` applies cleanly (both with Settings open and closed). |
| C44 (F-85, D48) | On a throwaway desktop profile with `-v` or `--debug`: test `shared_cleanup` with `dry_run = true` (logs per-file plan without moving files or taking a snapshot), then live with `archive` (`{Documents}\Desktop Archive`, clash numbering without overwrite), `space` / lens routing, and `recycle_bin` (blocked until `AllowCleanupRecycleBin = 1`, then moves to Recycle Bin without permanent delete), triggered on logon (`on_logon`), by age (`age` + `older_than_days`), and via `--verb clean-desktop`; verify pre-run auto-snapshot is saved, per-file log lines appear, and one **Undo** puts all cleaned files back. |

### Multi-monitor, pages, snapshots, rules & collections

| Area / ID | What to check |
|-----------|---------------|
| G15 (D21, D22, D38) | Whole-cell edge drag restores start size; drag stops at monitor edge (mixed scale); restart preserves aligned spaces at 125 %/150 %; Quick-hide exempt space snaps cleanly; folded drag guides; negative-coord monitor center line. |
| C26 (F-19, D38) | Mixed-DPI unplug/replug, primary change, rearrange, sleep/wake (takeover on/off): spaces park ("Disconnected monitor") and restore cleanly with no drift/undo; `Position ▸ Monitor` & Settings Monitor; Debug simulator & expanded Monitors table. |
| C27c (F-20, D39) | Tray/Settings snapshot & full backup (`snapshots\` folder), restore diff + missing-item report (never deletes/overwrites), single Undo, Desktop lock greys Restore, automatic `auto-*` snapshots capped at 10. |
| C28 (F-12, D40) | Multi-monitor named pages (`Work`/`Gaming`), move space between pages + `Pin to all pages`, floating switcher bar (arrows/pills/wheel), tray/hotkeys, optional swipe/tilt gesture, `Instant`/`Fade`/`Fly` transitions, Undo page delete, restart persistence. |
| C29c, C29d (F-21, D41) | Rules Settings page (add/reorder/edit/delete/missing target/Cancel). Disposable desktop (takeover on/off): existing files untouched; new files route by ext/glob/age (moves into lens, shortcuts into space), skip partial/locked downloads, manual review + snapshot + Undo/Redo. |
| C61e, C61f (D54, F-103) | `Organize desktop…` review (light/dark, 100 %/150 %, negative monitor coords, live layout previews, clash leaves file loose, Cancel leaves no folder, one Undo/Redo, cross-drive cancel leaves original). First-run offer once only for >10 eligible files (No default; never repeats). |
| C62a, C62b, C62d, C65, C66, C68, C69 (D58, D62) | `New collection…` three-pane window: themes/broad-first/installed-only, Steam/Epic/GOG games once with icons (on a PC with Epic Games Launcher `.item` manifests and GOG / GOG Galaxy titles installed, verify Epic `.url` shortcuts launch via Epic, GOG `.lnk` shortcuts launch with arguments/working dir and show `goggame-<id>.ico` or `.exe` icon, DLC/Unreal Engine are excluded, and Start menu twins are not duplicated), per-collection checked persistence + live preview (scaling large sets, icon tint), default views (`Games`=List, others=icons), Shelf/Sidebar/Grid fit vs Spotlight large, `Folders` theme (real-file lens preview, no OneDrive hydration, existing-lens note, moved Downloads). |
| C64 (D60, F-108) | `Suggest apps for a new space` (off by default): asks once on first telling title of empty session-created space (never `Projects`, drops, lenses, or locked), no layout tabs, live size preview, one Undo; note misses for `collections/titles.rs`. |

### Debug window & scripting verbs

| Area / ID | What to check |
|-----------|---------------|
| X4, X5, X7–X10, X12, X14, X16, X18–X20, Extras | `--debug`: startup ring log, level/filter/pause/auto-scroll/copy/save (Release has no console); tray `Debug…`, theme/resize/Tab; Delete all / Delete stress / Create test spaces (real-config warning, Recycle Bin only); Config dump/open; Diagnostics + Copy; Windows z-order/on-top/Monitors; System flags; Animations Play/All/settings box/¼× speed; Takeover toggle/re-sync/watchdog; Simulate theme/Explorer restart/read-only save/Crash watchdog; icon cache clear/Save now/Log events/Mark. |
| Debug table headers, GUI drop-downs, P21 | Dark/light column headers & resize; open panel drop-downs stay open across >3 s refreshes (scrollbars when overflowing); Bounce preview smooth without 1 Hz hitch; dark-mode readout scrollbars stay dark when growing past 8 lines and borders stay dark when shrinking back. |
| P32 (hook thread) | `Block the UI thread 2 s`: pointer smooth, keys/rename resume cleanly afterwards; verify `ENGINEERING.md` Keys table, Caps/Shift, second layout, popup menus, other-app Ctrl+C, outside clicks, Hooks readout, immediate Exit. |
| N5c, N5d (hide, settings, apply-theme), P23 | Real config: desktop entries + `--show`/`--new-space`/`--verb new-space` hand-off (exit 0) and cold starts; `--verb hide` (animation + tray/desktop state); `--verb settings` (opens/raises); `--verb apply-theme` (updates following spaces, stages in open Settings, cold start). |

### Install, upgrade, portable & auto-update

| Area / ID | What to check |
|-----------|---------------|
| Welcome, Fresh appearance (D56, F-104) | Clean Win10/11 profiles (light/dark, 100 %/150 %): opt-ins unchecked, Enter keeps icons, Esc/close discard opt-ins, starter layout (empty Apps + live redirected Downloads, no file moves), delete & relaunch stays empty, DeskSpace migration skips Welcome. Starter room for drops, compact Roll fold, Fade, hover/focus scroll bar, no motion with Win animations off. |
| E1, E2, P36, P35, P57, P58b, P62, B29 | Exe/tray/title/verb icons & version details. Single instance (Start relaunch shows spaces; `dev.ps1` runs beside installed). Unreadable config (`P35`), future version with 240-char filename (`P57`), read-only save alert once (`B29`). Held-open shortcut during space delete rolls back cleanly (`P58b`). Failed installer relaunches same config without repeating one-shot flags (`P62`). |
| E5–E7, E10–E12, F-45 auto-install, Update failure | Clean Win10/11 VMs (`R12`): zip includes `plinth-watchdog.exe`, per-user NSIS into `%LocalAppData%\Plinth.App` (no admin prompt), uninstall preserves config/storage, upgrade vX -> vY via tray & automatic 10 min idle install (portable greys auto-install), forced install failure (`TEMP=Z:\none`) relaunches old version with alert & icons intact. |
| C55 (D6) | GitHub `update-prerelease` feed keeps Latest badge on stable; opt-in toggle switches feeds cleanly; turning off discards pending ready offer and rechecks stable. |
| C41 (F-82, ARM64) | On a Windows 11 ARM64 device/VM: verify native ARM64 portable ZIP and `arm64-setup.exe` install into `%LocalAppData%\Plinth.App`, watchdog recovery, Debug Diagnostics reporting `aarch64-pc-windows-msvc` / `windows-aarch64`, and in-app update selecting the ARM64 feed; verify `arm64-setup.exe` refuses to install on an x64 PC. |
| C45 (F-86, MSI) | On a clean Windows 10/11 x64 VM: run `msiexec /i plinth_<ver>_x64_en-US.msi /qn /norestart` (exit 0), verify files in `C:\Program Files\Plinth`, `HKLM\Software\Microsoft\Windows\CurrentVersion\Run\Plinth`, Start Menu shortcut, and no Public Desktop shortcut; verify `STARTWITHWINDOWS=0` omits the Run entry and `DESKTOPSHORTCUT=1` creates the Public Desktop shortcut; sign in as a standard user and verify `Settings → Updates & About` + Debug Diagnostics show `managed/read-only` with self-update disabled; upgrade silently to a newer MSI and uninstall (`msiexec /x ... /qn`) verifying user config/storage under `%AppData%\Plinth` / `%LocalAppData%\Plinth` stay intact. |
| DeskSpace → Plinth upgrade | Sandbox/spare account: install `deskspace_0.4.1_x64-setup.exe`, enable Start with Windows, run Plinth installer (interactive and `/P /R` with takeover on): DeskSpace uninstalls cleanly, icons restore, config/storage migrate intact. |
| C52 (F-93) | Empty `plinth.portable` beside `plinth.exe`: config/storage/icons/packs stay local, skips DeskSpace migration, zero Run-key or desktop-verb registry writes. |
| P49, P50 | Multi-space composition clicks/folds/font Apply never show stale/other-space/blank frames. Cross-space Ctrl/Shift click & independent ticks delete only from the active space. |
| P52 (network share drop) | With a lens pointing at a live UNC share (or mapped network drive) alongside local lenses and normal spaces, disconnect the share (unplug/disable adapter or stop the share): verify other spaces stay responsive (hover tips, drags, menus, local lens updates all remain smooth), opening items/folders never freezes the UI thread, Ctrl+C / tray Exit finishes immediately, and reconnecting the share recovers the lens automatically. |
| P55 (taskbar right-click) | On Windows 11 dual monitors with takeover on: repeatedly right-click both primary and secondary taskbars after `Win+D`, exiting a fullscreen app/video, and closing space/desktop menus; verify the Windows taskbar menu always opens and Plinth's desktop menu never opens over a taskbar. |
| O6, O7, O8, P18b (script) | Run from unsandboxed `pwsh`: `Send-PlinthKey`, `Invoke-PlinthClick`, `Get-PlinthTrayRect`, `Invoke-PlinthDrop`, and `Capture state:` cloak diagnostics in `smoke.ps1` / `shadows.ps1 -Pixels`. |

## Found while working

One line per issue noticed but not fixed: file, symptom, suggested task.

- Explorer measurement helper (P14b, 2026-11-11): UI Automation + `ShellFolderView` + `SetWindowPos` could script Explorer cell/width comparisons in `OnScreen.psm1`.
- `app/files.rs` `prune_missing` and `drag_item_out` (2026-12-16): read items / `Path::exists` on the UI thread, stalling on disconnected shares (P52's family). Route through `App::request_item_facts` once delayed removal is accepted.
- `Command::SetSpaceView` (2026-12-20): previewing **Keep sorted** or another sort immediately reorders normal-space items; Cancel restores only the choice, and an unrelated save writes the new order. Decide whether to snapshot order or defer sort until Apply.
- Offline items (`D3`, 2026-11-16): unreachable drive/share items render identically to live ones with a generic icon. Decide whether to dim/badge them and note offline status in info tips.
- `win32/screen_capture.rs` (2026-12-12): `WDA_EXCLUDEFROMCAPTURE` covers space/shadow/overlays only; drag ghost, drag image, info tip, zoom pop-up, guides, and menus remain visible. Decide which follow their owner space.
- Low line coverage (B57, 2026-12-06): 16 `Ui`-coupled `plinth-app` files reported 0%–27% coverage via `scripts/coverage.ps1`, waiting on `R20`.
