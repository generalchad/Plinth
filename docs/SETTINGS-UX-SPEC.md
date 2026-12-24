# Settings UX review and implementation specification

**2026-12-20 · Baseline `f69d32a` · Proposed for maintainer approval**

This review covers Plinth’s Settings window, including its scope selector,
categories, search, controls, appearance and behavior pages, and the lifetime
of an edit. The implementation packets below are the handoff for the
workforce. Adopt the proposed decisions in [ROADMAP](ROADMAP.md) and schedule
the packets in [TASKS](TASKS.md) after approval.

## 1. Assessment

Plinth’s most valuable Settings feature is the distinction between application
preferences, shared space preferences, and an individual space or lens. A user
can establish a consistent desktop look and customize an exception without
repeating every setting. Preserve that model, the native Windows controls, the
live desktop preview, the ability to cancel a draft, and the direct entry point
from a space’s context menu. The existing cards, search, keyboard scrolling,
theme packs, and system-aware disabled controls are sound foundations.

The repository’s [Settings screenshot](media/settings-window.png) and [theme
picker screenshot](media/settings-themes.png) illustrate the original layout.
They predate several current features. The findings use the **current source**
as the authority, including the added search, title bar styles, built-in
themes, folding and animation overrides, and desktop lock. No live desktop
visual or assistive-technology evaluation was performed. Those checks require
a person with a screen.

| Priority | Finding and evidence | User impact | Proposed remedy |
|---|---|---|---|
| P0 | Preview and immediate actions coexist. `SettingsForm.apply_enabled` exposes a Boolean, with differing action semantics described in separate notes and tooltips. `Session.dirty` can remain set after an edit returns to its baseline. | It is hard to predict what has been saved, what Cancel will restore, or why Apply is enabled. A failed Apply must never create false reassurance. | Persistent session status, explicit action descriptions, baseline-derived dirty state, and reliable error recovery. |
| P0 | `build.rs` assigns fixed page and rail widths, sizes height from the tallest page, and centers the window. `window_style` omits resize/maximize, and `WM_DPICHANGED` synchronizes the title only. | At sufficiently small logical work areas (especially high DPI), the window can be wider than the monitor. Large settings pages dictate the window height even when a short page opens. Moving between monitors does not relayout the full window. | Resizable, work-area-constrained adaptive layout. |
| P0 | `search_pages` in `nav_groups.rs` deduplicates destinations by page index. `nav::matches` reads `form.pages` built for the current scope, even for results routing to another scope. `View` and `Animations` have scope-dependent labels, options or enablement. | Search can describe one space’s control in the context of another. A OneDrive lens’s Status option can be missed or advertised for a typical space. Repeated labels such as Effect also need disambiguation. | Scope-correct search data and stable destinations, with full result context. |
| P0 | `items_page` uses the same description for a space and a lens, although `recycles_on_delete` in `app/files/delete.rs` sends a lens’s actual folder item to the Recycle Bin. `app/files/shortcuts.rs` likewise writes a lens’s new shortcut into its linked folder. | A user might believe the X only unlists a lens item or that adding a shortcut changes only Plinth’s layout. | Scope-specific copy, explicit actions and confirmations that name the underlying effect. |
| P1 | `look_pages.rs` now puts title bar styling under Theme & colors, title shading and fold-button appearance under Background, scroll bars under Background, and corners away from Border & shadow. | Finding the control for a visible part of a space requires guessing across pages. The longest pages grow as features accumulate. | Organize appearance around the part being changed, with dedicated title-bar and scroll-bar pages. |
| P1 | `SettingsScope.marked` is an accent dot representing any of three independent overrides. `banner` has generic Customize / Follow All spaces labels, and theme selection can customize a space by itself. | A user may assume customizing folding changes appearance or that an override marker means every page is customized. “Copy from All spaces” can be mistaken for restoring inheritance. | Named inheritance states, explanations of independent overrides, and a direct link to the relevant shared page. |
| P1 | The header’s name/icon actions rely on double-clicking owner-drawn static controls (D26). Delete occupies the same header position as the inheritance action and is omitted on override pages. The source comments acknowledge that Delete has no disabled state while desktop lock is active. | Rename and icon changes are hard to discover or reach with a keyboard. Delete appears in a prominent, inconsistent location and may appear available when blocked. | Explicit space management actions, discoverable with keyboard and screen reader, and a separated remove action. |
| P1 | `field.rs` uses fixed-height single-line label and checkbox controls; the header banner truncates to one line. `note_field` measures notes at creation, while the update path changes their text later. | Long labels, translated text, changing error messages, and larger fonts may be clipped. Crucial reasons for disabled settings can be lost. | Measured wrapping rows, reflow on content changes, keyboard/screen-reader names and disabled reasons. |
| P1 | The Theme picker offers a dropdown with a placeholder; the current built-in theme catalog contains visually distinct operating system eras. Theme actions are stacked as equal-size buttons. The explanatory text refers to the old Look heading. | Selecting a theme by name can be trial and error. The picker gives little indication of whether a theme still matches after a customization. | Clear current theme state, compact action rows, and a safe, representative visual sample. |
| P1 | Updates and backup are accessible, but their explanatory notes combine several concepts. Privacy combines a session-only command with saved preferences on the same card. | Users can confuse settings backup with content backup, temporary privacy with persisted behavior, and update policy with the check-now command. | Distinct cards, accurate labels about timing and consequences, and visible operation state. |
| P2 | `Session::select_scope` falls back to the first page for a different scope, and `nav::choose` clears all collapsed category groups. The scopes list is a flat list with indents. | Switching between many spaces or searching interrupts the navigation context. | Keep the corresponding page or last compatible page, preserve scroll/focus where appropriate, and give the scope list a filter in compact mode. |
| P2 | The new-space width/height and startup stagger rows in `config_pages.rs` declare a percent suffix despite pixel/millisecond labels. The editable value currently displays a bare number. | A future renderer showing the suffix would misrepresent units. | Correct the metadata and display the unit beside the editable number. |

The P0 work takes precedence over visual enhancements. The proposed changes
build on D26 (Settings scope and polish), D47 (table-driven settings and
field-scoped merges), D50 (backup), D55 (themes), and D57 (desktop lock).
P60 and P64 in TASKS already own the outstanding preview and update
reliability work. Integrate with those tasks before changing session status or
update behavior.

## 2. Information architecture

Keep the words **Plinth**, **All spaces**, **Space**, and **Lens**. Users need
to know the target before they choose a preference. An individual space or
lens is a separate scope, with its name and type displayed. All spaces means
shared preferences, and its creation defaults affect future objects. It does
not mean that every existing individual override is replaced.

### Proposed page map

The following is the target navigation design. It specifies changes to
`settings/nav_groups.rs`, not a parallel list to maintain after implementation.
Page and field identity stays stable. Each page has a single canonical place
within its scope. General search and contextual destinations point there.

| Scope | Group | Pages in order |
|---|---|---|
| Plinth | Application | Startup & interface · Desktop integration · Keyboard shortcuts · Updates & about · Backup & reset |
| All spaces | Appearance | Theme & colors · Background · Title bar · Border, corners & shadow · Scroll bars · Icons & labels · Fonts · Space icons |
| All spaces | Behavior | Folding · Moving & resizing · Zoom & filtering · Animations · Privacy |
| All spaces | New spaces and lenses | New spaces · New lenses |
| Individual space | This space | Overview · View · Items · Tabs · Folding · Animations · Privacy |
| Individual lens | This lens | Overview · Folder · View · Tabs · Items · Folding · Animations · Privacy |
| Individual space or lens | Appearance | Theme & colors · Background · Title bar · Border, corners & shadow · Scroll bars · Icons & labels |

Space and lens page groups share appearance, Folding and Animations through
the existing inheritance rules. Fonts remain shared only. The Space icons
page governs automatic/download behavior for space icons, while choosing an
individual icon is an Overview action. Do not conflate the two.

The additions to the page map are Overview, Title bar and Scroll bars. Append
their `Page` variants to `Page::ALL`. Extend `Page::LOOK` for the new
appearance pages, with its consumers, rather than duplicating the inheritance
condition. Keep the existing `Page::General`, `Page::Border`, `Page::Hotkeys`
and other identities while their displayed titles change. Keep field ids on
every existing control, moving the controls between page builders where
required. Preserve all values and field handlers.

### Reorganize the current content

| Destination | Change to existing grouping |
|---|---|
| Theme & colors | Theme card first, then space color mode and custom colors, then Selection & controls. Keep selection colors, item highlight radius and control style in the latter card. Move the Title bar card out. |
| Background | Material and tint controls, surface sheen, background compatibility description. Move title-bar shading, fold-button appearance, corners and the complete Scroll bar card out. |
| Title bar | Move the existing Title bar card from Theme & colors here. Add the existing title shading and fold-button appearance from Background. Order cards as Style & fill, Title text, Layout & buttons. Folding behavior remains on Folding. |
| Border, corners & shadow | Preserve Border and Shadow cards, inserting Corners and its compatibility note between them. Allow the full navigation label to wrap so all three components are discoverable. |
| Scroll bars | Move the complete scroll-bar card here, retaining style, visibility, shape, thickness, color, track and opacity dependencies. |
| Icons & labels | Keep presets and existing label/overlay groups. Introduce the preset description immediately below the selector, explaining that only Custom exposes manual size, spacing and padding. |
| Startup & interface | Rename General. Keep startup choices grouped and label the Settings/menus color scheme **Plinth color mode**. The theme pages’ color mode is **Space color mode**. |
| Desktop integration | Use separate Desktop icons and Quick-hide cards. Put Keep loose icons visible under Quick-hide and explain that it applies when Quick-hide hides Plinth’s spaces, whether or not desktop takeover is active. Add a page link to All spaces → Moving & resizing and one to Keyboard shortcuts for desktop lock. |
| New spaces / New lenses | Page description says that only new objects receive these defaults. Use **Size & identity** for the existing new-space title/dimensions/lock/icon card, then View and Sort. The new-lens Folder card precedes View and Sort, matching an individual lens. Reuse shared field builders. |
| View / Folder | Retain the scope-specific view, sort, grouping, folder, title and filters. Keep Fit to contents and Quick-hide exceptions on View. Use an action link to the relevant global Zoom & filtering page. In Folder, show the full read-only location, folder availability if applicable, and distinguish Change folder’s immediate behavior. |
| Animations | Give each animation kind its existing card. Put shared Startup order and Delay between spaces in a **Desktop startup sequence** card after the effects (All spaces only). Individual pages show a read-only explanation and a link to the shared card. Keep the stable field shape using the existing disabled/shared handling until the renderer supports hiding whole cards. |
| Privacy | All spaces: a **Privacy mode now** card for the temporary switch; a **What privacy mode hides** card for persisted options. Individual: separate **Privacy mode** and **Screen capture** cards, with distinct descriptions. |
| Updates & about | Updates first, then product version, licensing/credits and configuration location. Separate check-now from saved update preferences and show update availability or progress. |
| Backup & reset | Separate **Settings backup** and **Reset settings**. Within backup, export and import each get their own description and action. Keep future layout backups on a separately named layout section as D39 is implemented. |

Do not create an undifferentiated Advanced page. Less common controls belong
under their relevant heading, with a logical order and a useful description.
The proposed page splits amend D26’s previous four-look-page constraint.

### Overview for a space or lens

Overview is the default when entering an individual scope from the global
Settings window with no compatible prior page. Existing explicit page entry
points still open their intended page. The header names the space, distinguishes
a normal space from a folder lens, and keeps the existing desktop highlight.

1. **Identity**. Show the current icon and name, explicit **Rename** and
   **Change icon…** actions. Invoke the same rename and icon picker paths as
   the header’s double-click shortcuts. State “Takes effect immediately.”
   For a lens, describe the linked folder and provide **Folder settings**.
2. **Shared settings**. Show the independent Appearance, Folding and
   Animations states as “Follows All spaces” or “Customized”. Each has a
   **View settings** link to its first appropriate page in the current scope.
3. **Manage space** or **Manage lens**. Offer **Delete space…** or
   **Remove lens…** with the scope-specific consequence and current desktop
   lock state. Explain the existing fate of stored items versus linked items,
   or the fact that removing the lens does not delete the linked folder.
   Use the existing app delete/refusal/Undo path and confirmation. If an
   empty space currently deletes with no confirmation, add confirmation for
   that Settings entry too so the ellipsis is accurate and accidental clicks
   do not delete it. Remove the destructive header button once this exists.

This page does not own settings already listed elsewhere. Its links navigate
to the canonical page, with the current session and selected `SpaceId`.

### Future features

Use the same ownership rule as features in the Roadmap land. Desktop-wide
Quick-hide gesture and desktop integration belong in Plinth; shortcuts for
those commands belong under Keyboard shortcuts. Wallpaper, icon tint and
per-space presentation go with the relevant appearance component, with the
scope determined by the feature’s decided data model. Layout snapshots,
desktop pages and cleanup rules need explicit feature-purpose pages when
their tasks define them. Organization-enforced preferences should use the
same reason/disabled mechanism as existing restrictions (D48), with
“Set by your organization” when supported. Avoid empty navigation entries
before a feature exists. Translation (R18) should be able to replace labels,
help text, and search synonyms without rearchitecting Settings.

## 3. Window and visual design

Use Plinth’s native Windows dialog typography, theming, accent palette and
rounded cards. Settings must remain visually consistent across space themes,
including Windows-era theme packs (D55). The improvements apply to the
Settings window, with the shared drawing components reused where appropriate.

### Responsive geometry

A first version is built (ROADMAP D26, amended 2026-12-24), with its own
numbers in `plinth-platform/src/settings_layout.rs`. The rest of this section
is still a proposal.

All sizes below are logical pixels (DIPs at 96 DPI), then scaled through the
existing DPI helpers. The following values are design targets for the pure
layout calculation. Track the actual client area excluding the window frame.

| Item | Design target |
|---|---|
| Initial client size | 1120 × 720, individually clamped to work area less frame and an 8-DIP margin on each edge when available |
| Wide layout (client width ≥ 1040) | Scope list 184, categories 208, with 16-DIP separations/gutters. Remaining width for the page. |
| Compact layout (width 680–1039) | Single 200-DIP navigation column, scope selector above the category list; remaining width for the page. |
| Narrow layout (width < 680) | Page takes full width. Show a **Navigation** button and the current scope; opens an owned/focus-managed navigation panel with search, scope and categories. Selecting a destination closes panel and focuses the page. |
| Minimum usable work area | Support at least a 640 × 360 logical work area. For smaller available sizes, still clamp the frame within the monitor and prioritize navigation, scrolling, and command actions; no unbounded minimum that forces the window off screen. |
| Content | Center remaining page content in its allocated width with a max width of 760 DIPs; 24-DIP page padding wide, 16 compact/narrow. Reserve scroll-bar width on every page to avoid horizontal jumps. |
| Header/footer | Header sized from wrapped text; footer min 56 DIPs, wraps status over buttons when needed. Neither the footer nor the navigation controls scroll with the page. |
| Type | Existing platform body role for labels, heading roles for page/section titles, strong role for nav groups. Use system font measurements for all wrapping. Maintain native window font and respect system text scaling. |
| Spacing and controls | 16 between section cards, 12 card padding, 12 between label and control; rows at least 36 DIPs high, buttons at least 32 DIPs high with measured widths. 8-DIP focus reveal margin. Native trackbars, checkboxes and combo boxes. |

Window becomes resizable/minimizable/maximizable and opens centered within
the launch monitor’s work area. A resize or monitor/DPI change recalculates
geometry, fonts, card bounds, scrollbar ranges and hit regions. Clamp the
suggested DPI-change frame into the destination work area. Never use the
tallest page to determine the initial window height. Session-only window
geometry stays local to the Settings window; persistence can be considered
separately. Preserve active page, focused field, typed text, scroll anchor,
query and pending changes throughout relayout. Do not destroy and reopen the
dialog on each `WM_SIZE` or repaint the desktop during a Settings-only resize.

Wide example (schematic, not to scale).

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│ Plinth Settings                                                        ─ □ × │
├─────────────────────────────────────────────────────────────────────────────┤
│ Search settings (Ctrl+F)                                                    │
├──────────────────┬───────────────────┬──────────────────────────────────────┤
│ SETTINGS FOR     │ Appearance        │ All spaces                           │
│ Plinth           │   Theme & colors  │ Title bar                            │
│ All spaces    ●  │   Background      │ Shared by spaces using this look.    │
│                  │ ▌ Title bar       │                                      │
│ YOUR SPACES      │   Border, corners │ Style & fill                         │
│ Work · Space     │   & shadow        │ ┌──────────────────────────────────┐ │
│ Projects · Lens  │   Scroll bars     │ │ Title bar style       [       ▾] │ │
│ Games · Space    │   Icons & labels  │ │ Title bar color       [       ▾] │ │
│                  │   Fonts           │ └──────────────────────────────────┘ │
│                  │   Space icons     │                                      │
│                  │ Behavior          │ Title text                           │
│                  │   Folding         │ ┌──────────────────────────────────┐ │
│                  │   ...             │ │ ...                              │ │
├──────────────────┴───────────────────┴──────────────────────────────────────┤
│ Unsaved changes · Previewing                         [OK] [Cancel] [Apply]  │
└─────────────────────────────────────────────────────────────────────────────┘
```

Compact example, on an inherited appearance page.

```text
┌─────────────────────────────────────────────────────────┐
│ Plinth Settings                                    ─ □ × │
│ [ Search settings (Ctrl+F)                             ] │
├────────────────────┬────────────────────────────────────┤
│ Settings for       │ Work · Space                       │
│ [ Work          ▾] │ Theme & colors                     │
│ This space         │ ┌────────────────────────────────┐ │
│   Overview         │ │ Appearance follows All spaces. │ │
│   View             │ │ [Customize appearance]        │ │
│   Items            │ │ [Edit shared appearance]      │ │
│ Appearance         │ └────────────────────────────────┘ │
│ ▌ Theme & colors   │ Theme                              │
│   Background       │  [ Choose a theme...          ▾ ] │
│   Title bar        │  ...                               │
├────────────────────┴────────────────────────────────────┤
│ All changes saved                 [OK] [Cancel] [Apply] │
└─────────────────────────────────────────────────────────┘
```

### Component behavior

- The navigation selection is indicated by a persistent background, accent
  indicator and text weight; focus is distinct from selection. Use system
  colors in Windows contrast themes. Do not communicate inheritance,
  errors or lock solely through color or dots. Navigation rows should
  expose full names and types to assistive technology, with truncation only
  on secondary list text and full-text tooltip on overflow. The active
  group must expand whenever navigation selects one of its pages.
- For a standard row, place the label on the left and input on the right
  when the combined measured requirements fit. Allow labels to wrap without
  overlap. If the usable card interior is less than 460 DIPs or a long
  label/control cannot fit, stack the label, description as appropriate, and
  input. Full-width checkbox labels wrap. Use a read-only, selectable text
  control for file paths; give all values a complete accessible name.
- Use a standard native checkbox for Boolean draft edits, retaining its
  checked/unchecked behavior. Describe immediate switches explicitly in
  their row. Range controls show the value and units; editable numeric
  values display the unit beside the edit and clamp/reject invalid input
  consistently with existing validation. Color rows show a swatch plus a
  text value and have a keyboard-accessible picker button with the setting
  name. Buttons for files/dialogs end in an ellipsis; plain navigation links
  and actions without a dialog have no ellipsis.
- Use neutral cards and borders drawn from existing `UiColors`; prefer one
  accent for selection and focused actions. Keep normal essential text at
  least 4.5:1 contrast against its surface and focus/control boundaries at
  least 3:1 where needed to perceive them. Disabled controls use the system
  disabled palette with a readable adjacent reason. High contrast uses
  system colors, including the selected item, focus rect and hyperlinks.
- Reuse existing scroll behavior for sliders, closed/open combos and keyboard
  input per D26. A focused item scrolls into view. Keep the existing page
  top behavior for a newly visited page; preserve its scroll when relayout
  occurs or when returning within the same scope session. Revisit the wheel
  decision only through an explicit Roadmap amendment.
- Pending text, validation, dynamic notes, and long paths must survive
  layout changes. Notes that change from empty to multiple lines trigger
  measurement and reflow for the affected page, updating cards and scroll
  extents before painting. Error text is visible and announced near its
  input. Avoid clipping even in the pseudo-language defined by R18.

### Keyboard and accessibility

Tab order is Search, scope navigation, page navigation, header actions,
page fields in visual order, then OK, Cancel, Apply. Arrow keys navigate
lists/choices, Space toggles checkboxes and expands/collapses focused nav
groups, and Enter activates the focused action (or default OK for ordinary
dialog context). Ctrl+F puts focus in search; Esc clears active search first.
Esc within the navigation panel dismisses it first and returns focus to its
opener. Escape from the normal window retains the existing Cancel behavior.
Modal dialogs keep their own key handling. Rename via the Overview action
or F2 when the editable identity header has focus. Retain the existing
mouse double-click shortcuts.

Make native controls carry their label, role, checked/value state and
availability through MSAA/UI Automation. Associate separate static labels
and input controls with actual accessible names, including slider value
edits and owner-drawn swatch buttons. Provide an accessible name and title
for each custom navigation row, its selection and expansion state, the
scope selector, inherited states and status. Use existing native control
accessibility where sufficient. Add providers or accessible objects for
custom elements that otherwise fail Narrator’s inspection. Focus a disabled
search result’s explanatory text or the available action that enables it,
without changing the setting. Do not hide a focus ring behind an overlay or
make a tooltip the sole means of accessing an action.

The Items preview is an interactive surface with potentially consequential
file operations. Provide a keyboard-reachable native list of its current
preview items and explicit **Add shortcut…** / **Remove selected…** actions
with complete accessible names and existing confirmation semantics. For a
lens, the latter action reads **Recycle selected file…** and the Add action
explains that the shortcut is created in the linked folder. Back the list
from the same preview data, virtualizing rows for large collections. Preserve
bounded worker-backed icon requests and existing mouse shortcuts. If no item
is selected, removal is disabled with a reason. Pass the stable space/item
identity and revalidate it after the confirmation dialog pumps messages,
before acting on the file or model. Never operate on a replacement at a
stale index. The confirmation must identify the intended item and actual file
consequence.

## 4. Scope, search and inheritance

### Scope selection and page memory

The wide scope list has two shared choices and a separately labeled list of
individual objects. The compact scope selector exposes those same choices,
with the current name/type, a searchable or type-to-select list, and an
empty-list indication when no spaces exist. Duplicate names display the
type and a stable disambiguator such as their desktop index; identity stays
bound to `SpaceId`. Do not persist the index as identity. No page switch
commits or discards pending preferences. On scope change, use the equivalent
current page if listed (including shared/individual Folding and Privacy),
otherwise use that scope’s last compatible page this session, otherwise
General/Theme/Overview as appropriate. Preserve the existing explicit
opening destinations, folder-lens menu routes and desktop highlight.

Group collapse state is session-local and keyed by semantic group. A search
result or deep link expands its group only. A deleted scope falls back to
All spaces or a still-valid destination, without redirecting a pending edit
to a different space. During ordinary value refreshes preserve focus, scroll
and navigation selection.

### Scope-aware search

Search is persistent across the top of the Settings window, with the hint
“Search settings (Ctrl+F)” and an accessible clear button. The compact
navigation panel exposes the same search control. Typing opens a result
view without changing or applying a draft. Escape or clearing restores the
previous navigation/page and scroll. Result rows use two lines, with the
setting/action name first and full context second:

```text
Duration
All spaces › Animations › Startup

Duration
Work (Space) › Animations › Fold

Show sync status
Documents (Lens) › Folder › Contents
```

The app supplies scope-correct searchable entries using its page builders
and the same applicability predicates used by rendering. Provide entries
for Plinth, All spaces, the selected individual, and the other existing
individual scopes. Use stable destinations `(Scope, Page, field id)` in the
app. Across the platform boundary use an opaque `SettingsScopeKey` string
newtype supplied by the app (`app`, `all`, `space:<SpaceId>`). The platform
stores and compares the opaque keys. Add a data-only `SettingsDestination`
carrying that key, the existing page index and an optional field id. Use it
in a `NavigateTo` event for search and page links. A missing field id opens
the page at its top. Resolve the selected entry against current scope
identity and field presence
before navigation. If removed, show “This setting is no longer available”
and refresh the results. Use `search_pages` as the seam for this change;
replacing index-only routes requires updating `SettingsNav`, `SettingsEvent`,
the app’s search handling and native navigation tests as one unit.

Reuse the existing match on field labels, card headings, page titles and
available choice labels. Add a small set of English synonyms attached to
the canonical row or section metadata (for example startup/login, theme/
appearance, shortcut/hotkey, lock/freeze, filter/search, capture/screenshot).
No index of item names, paths, arbitrary text field values or other private
data contained in spaces. No network activity. Do not use `build_form` with
icon requests for every scope on each keystroke. Build reusable pure search
descriptions from page builders, sharing invariant rows and caching per-scope
differences until relevant data changes. The renderer filters these data.

Match all whitespace-delimited terms, case-insensitive. Sort by exact label,
label prefix, other label match, heading/page/choice/synonym match, then by
scope (selected, Plinth, All spaces, remaining list order) and page/field
order. Limit the displayed result list to the first 100, show the total
result count and prompt to refine if capped. Optional scope filter **All
settings / This scope** reduces repetition, default All settings. An empty
result view says “No matching settings. Try another term.” and leaves search
focused. Clicking, or selecting with arrows and Enter, reveals the actual
field in its actual scope, expands its category and focuses the control (or
reason/action for an unavailable control). Read-only and disabled results
remain discoverable; label their state and keep keyboard navigation to the
available explanatory action. Search must never trigger a result’s action.

### Inheritance and disabled states

On an individual scope, show the following compact status panel above every
appearance, Folding or Animations page. Wrap the description or stack the
actions at narrow widths.

| State | Copy | Actions |
|---|---|---|
| Inherited | “Appearance follows All spaces.” (or Folding/Animations) “Shared changes will appear here.” | Customize appearance / Customize folding / Customize animations; Edit shared appearance / Edit shared folding / Edit shared animations |
| Customized | “This space has custom appearance.” (or folding/animations) “Changes here affect this space only.” | Follow All spaces; Edit shared appearance/folding/animations |
| Shared | “Applies to spaces and lenses using these shared settings.” | None |
| Creation defaults | “Applies to new spaces [or lenses]. Existing ones keep their settings.” | None |
| Individual-owned | “Applies to this space [or lens] only.” | None |

Following All spaces is a draft operation that removes only the relevant
override. Use confirmation wording when doing so replaces a customized
value: “Use the shared appearance for Work? Its custom appearance will be
discarded on Apply.” Cancel restores the earlier override. “Copy from All
spaces” on a customized theme page becomes **Copy shared look** with the
description “Copies the current shared look into this space’s custom look.”
For an inherited space, the copy action is disabled with a reason that it
already follows shared appearance. Selecting/loading a theme while inherited
still creates an appearance override and previews immediately. Explain this
beside the theme choice. Saving a theme writes a file immediately and can
use inherited values. These are distinct from the other two override types.

The scope row indicates customized state through a small glyph plus the
accessible description “Custom appearance”, “Custom folding”, “Custom
animations”, or a combination. Overview supplies the exact three values.
Do not change the semantics of `Space::custom`, `Space::fold` or
`Space::animations` to support this display.

Represent restriction reasons in the form from the same predicate that
determines enablement. Extend `Setting`/`Env` and `Field` to carry a reason
via a typed availability state (enabled, disabled with reason, read-only),
providing a default for ordinary enabled rows and an explicit reason for
hand-written disabled fields. Keep OS/model enforcement in place. Inherited
reasons live at page level to avoid repetitive notes for each individual row.
Other disabling conditions need a discoverable explanation with these rules.

| Condition | Reason/action |
|---|---|
| Desktop locked | “Desktop is locked. Unlock it to move, resize, rename, or remove spaces and items.” Expose the lock state; link to Keyboard shortcuts. Use the existing desktop-lock gate and greying rule for each applicable operation. |
| Current appearance preset controls the value | “Choose Custom to change this setting.” |
| A system setting disables animations | “Windows animation effects are off.” Existing link opens Windows animation settings. |
| Chosen effect/material/view does not use an option | “Not used by [selected option].” Use the actual selected option label. |
| OneDrive-specific control on a non-OneDrive lens | “Available for OneDrive folders.” |
| Update/download unavailable | Use the existing configured/portable/installed build predicates and name the relevant limitation. |
| Parent toggle off | Name the parent setting and indicate it must be on to enable this preference. |

## 5. Edit lifetime and safety

Preserve D11, D47 and D50. Settings is one transaction across every scope.
Keep the familiar OK, Cancel, Apply commands in their original order with
OK as the default. Footer status is independent of navigation and always
visible. Proposed user-facing text:

| State | Footer | Apply |
|---|---|---|
| No pending draft | “All changes saved” | Disabled |
| Pending changes | “Unsaved changes. Appearance previews on the desktop.” | Enabled (unless validation blocks it) |
| Validation error | “Check the highlighted setting before applying.” plus inline message | Enabled for validation/retry. Attempt focuses the first invalid field without committing any changes. |
| Applying asynchronously, if introduced by the owning work | “Applying changes…” | Disabled until completion |
| Apply succeeded | “All changes saved” | Disabled |
| Apply failed | “Changes weren’t saved. Retry Apply or Cancel.” plus actual error | Enabled for retry, subject to validation |

The app derives this state from the committed session baseline and staged
values. Compare persisted preferences, override snapshots and pending hotkey
text against the committed baseline rather than comparing entire config or
the desktop model. Exclude runtime-only actions, monitor rect changes,
immediate operations and unrelated file/layout edits. A user returning all
staged values to their prior values clears the dirty indication. Maintain
pending import/reset intent until applied or canceled if it would have a
distinct committed effect (including its backup and recent colors). The
status must update on a successful Apply, failure, field-scoped external
menu edit, scope change, import/reset, and model change. Keep the same
failure/recovery boundary in `apply_settings_with`; do not derive saved
state from UI events or trust a failed save. Build on P60 and D47. Avoid a
full config clone or an O(items) scan for each slider event.

OK applies and closes only on success. Apply applies, stays open and advances
the committed baseline only on success. Cancel and the window X discard
pending changes and close, restoring values to the last successful Apply.
Preserve normal Escape behavior and rely on consistent feedback, with no
new confirmation on ordinary Cancel. Immediate actions remain committed for
Cancel and use their existing Undo support where present. Export of settings
continues to write the draft as currently shown. No autosave-on-navigation.

Give immediate actions their own rows with clear labels and nearby text.
The table below specifies copy for the confusing cases, not changes to their
model semantics.

| Action | Contextual copy |
|---|---|
| Rename, Change icon | “Takes effect immediately.” |
| Change folder | “Changes this lens’s linked folder immediately. Cancel in Settings will not restore the previous folder.” |
| Fit to contents | “Resizes this space immediately.” For Details preserve its existing column/width explanation. |
| Add shortcut / Remove item on a space | “Takes effect immediately. Stored files go to the Recycle Bin; items shown in place are removed from the space and their files stay where they are.” |
| Add shortcut / Recycle item on a lens | “Adds the shortcut to the linked folder. Deleting an item moves the actual folder file to the Recycle Bin. Both take effect immediately.” |
| Privacy mode for all spaces | “Turns privacy mode on or off now. This lasts until Plinth closes.” |
| Save theme / Export settings | “Writes a file now, using the settings currently shown.” |
| Load theme / Import settings | “Previews the selected file. Apply keeps it; Cancel restores your previous settings.” |
| Reset to defaults | “Resets saved Plinth preferences after Apply. Your spaces, lenses and items are kept.” Confirm before staging. |
| Start with Windows / desktop integration / hotkeys | “Takes effect after Apply.” Continue using D50 confirmation for imported/restored system changes. |

Keep immediate file operations under existing confirmations. Use the
desktop-lock gate to disable or reject unsupported actions. A draft cannot
leak into ordinary saves, a failed write cannot clear the footer, and
independent menu changes must update only their own committed baseline field.
These are behavioral requirements of the reliability tasks already in the
repository. Show current state based on the app’s actual response to each
action, including when an operation is refused or fails.

## 6. Page enhancements

### Theme selection

The minimum design retains the native theme control and shows the current
appearance match above or beside it, showing the actual catalog name for a
matching look or “Custom look” if the staged effective look does not match
one. A theme’s identity and matching logic must use existing comparison and
apply routines. Label the match “Current appearance” because a shared theme
may carry optional animations and creation defaults in addition to its look.
When several looks match, display the first matching catalog entry in order.
Disambiguate duplicate display names with origin (built-in or saved file).
Keep built-in themes first in their existing catalog order, followed by saved
themes, with an accessible indication of origin. No second catalog or
persisted duplicate theme name. Preserve the system accent behavior and the
scope-specific effect of loading a theme file. Use the existing `ThemeFile`
catalog/pack dialogs and events. Rename the controls **Save theme…** and
**Load theme from file…**, then put **Restore default look** / **Copy shared
look** in a distinct reset row with scope-specific copy. Update the theme
description to say “A theme sets space appearance, including fonts.” On All
spaces add “Some themes also set animations and defaults for new spaces and
lenses.” On an individual scope add “Loading a theme customizes the
appearance of this space only.” These follow the current D55 apply semantics.

As a follow-up, include a 280 × 140-DIP (maximum, scale down to fit card)
sample space within the Theme card. Show a title, three generic icons with
labels, one selected item, and a neutral patterned background sufficient to
distinguish translucent and solid looks. Label it **Appearance preview**.
Render from the staged effective look and typography using the existing
scene/renderer abstractions. It is read-only, has no file paths or real
items, never loads shell icons, creates desktop spaces or mutates the
model. Changes to the selected theme or applicable appearance setting update
the sample when those values change. Use a synthetic scene and a bounded
cached rendering at the sample size/DPI; invalidate on theme/system accent,
font, look or DPI changes. Use the existing opaque drawing fallback on
unsupported material modes and label the sample “Illustrative preview”
if it cannot represent a live Windows backdrop. Treat the sample as a
supporting visual; the existing desktop preview remains the authoritative
view of material effects. No animation preview or theme-store downloads are
required to ship this improvement.

### Updates & about

Use the updater’s actual state for a small status label near Check for
updates now: “Checking…”, “Up to date” (only after a successful check),
“Update available”, “Downloading…”, “Ready to install” (where supported),
or the error reported by the update operation. Initial/unavailable state is
“Last check: Never” or a known last-check time, or the build-specific reason
checking is unavailable. Show installed vs portable capability and why
auto-install may be disabled. Do not infer completion from clicking the
button, initiation of a background check, or changing a staged update
preference. P64’s state/transition design owns the source of truth. Keep the
existing check/install/channel switches and update flow. Version and config
location are selectable or have a **Copy** action; reuse the clipboard path
and licensing generated from the existing catalog. Avoid a new About dialog.

### Backup & reset

The export row says it saves preferences, theme, and defaults currently
shown. The description explicitly names that spaces, items and managed
files are excluded. Import previews and needs Apply. Reset is visually
separated from the file operations, with a neutral confirmation button.
After importing, identify the chosen backup name in the draft status until
Apply or Cancel; no sensitive absolute path is needed there. If the pack
cannot be loaded, show its actual error and keep the current draft. Keep
D50’s automatic pre-apply backup, rollback, and confirmation for imported
system changes. “Restore default look” on the theme page continues to
reset appearance only. If D39 is built later, add a clearly distinguished
layout/snapshot destination with its own storage semantics.

## 7. Implementation packets

Each numbered packet is a proposed work item description, to be assigned
an unused task id when scheduled. One packet per logical commit, splitting
along the indicated seams if needed for review. Assign the engineering lead
to approve the design and review architecture, workers to implement, and
reviewers/testers to verify the acceptance criteria. Follow the project’s
[engineering rules](ENGINEERING.md), task recipes and extension points.
Packets with changed page structure or new field/button identity must
extend the existing completeness guards. Update the current-behavior docs,
Roadmap decision/index, Unreleased changelog and human test compendium as
applicable in the corresponding implementation commit. Retire the packet’s
task from TASKS when done. The final specification can then be retired as
a plan, leaving the code, approved decisions and remaining tasks as sources
of truth.

### 1a. Correct labels, units and immediate-action copy (P0/P1, independent)

**Owner:** app worker. Files: `settings/config_pages.rs`, `look_pages.rs`,
`pages.rs`, `view_fields.rs`, `fold_fields.rs` and `settings/mod.rs` for
existing copy, plus `ui.rs` where the unit metadata is defined.

Apply the specified copy that can ship before navigation changes, including
changing `items_page` to take the scope kind and use the correct file-action
description for a space or lens. Fix incorrect suffixes on default
width/height and stagger delay to px and ms.
Use the original table sources, with existing labels/search synonyms and
field identities. Keep the theme note accurate for the scope and D55.
Separate temporary privacy and backup/reset cards with new heading ids
only when needed. Review D50’s stale amendment about backup being on General
against the actual Backup page and record the approved location in ROADMAP.

**Done when:** each affected form shows the right labels, unit and timing
description; existing handlers and pack semantics remain reachable; tests
assert field units and changed note guidance in the relevant page builders,
including the scope-specific Items text for both file consequences.

### 1b. Stable identity for Settings item actions (P0, independent)

**Owner:** app/platform pair. Files under `plinth-platform/src` include
`ui.rs`, `input.rs` and `win32/settings_window/preview.rs`. Files under
`plinth-app/src/app` include `settings_session/mod.rs`, `files/delete.rs`
and the existing desktop-lock gate.

`SpacePreview` carries its source `SpaceId` when available, and each
`PreviewItem` carries its actual `ItemId`. Replace index-only removal events
with the captured space and item identifiers. The preview can still use an
index for tile geometry but resolves it at the input boundary. On release,
validate that the pressed identity is still the same visible item. Route the
action through the existing delete path with the stable identity. Resolve the
item against the same space and verify its path and consequence again after
the confirmation dialog returns, before deleting files or mutating the
model. Recheck desktop lock at the same point. If anything relevant changed,
refresh the preview and report that the item or its location changed, with no
removal. Handle the Add event with the captured target space identity and
validate its existence/lock state when executing the existing shortcut flow.
For an unavailable lens folder the add/remove controls show the relevant
reason. Preserve model and file-operation semantics, confirmation choices and
Undo. Reuse this event path for packet 7’s keyboard-accessible controls.

**Done when:** tests capture an item, reorder or refresh the lens/space
before action and before confirmation completes, remove the item, lock the
desktop, or change the linked folder, and verify the command never mutates a
replacement item. Existing legitimate removal still recycles the appropriate
file or unlists the linked item. Check test fixtures only; the user’s real
files and profile stay untouched.

### 2. Page map and card reorganization (P1, after 1a)

**Owner:** app worker. Files: `settings/nav_groups.rs`, `look_pages.rs`,
`settings/mod.rs`, `config_pages.rs`, `session.rs`, `ids.rs`, and app entry
points referencing pages. Split Title bar and Scroll bars into builder
functions, append new page variants, extend the shared look designation and
navigation table. Move the existing rows and headings, keeping their own
setter and field id. Change card order exactly
as in section 2. Defer Overview until packet 6. No config migration.

**Done when:** all existing fields and button actions remain reachable on
the correct scope, each page is listed once per relevant scope, every
existing field id maps to the same edit/action as before, and page indexing,
all forms and entry-point tests pass. Add tests covering moved cards on shared
and custom per-space forms and ensuring the four original look pages plus
the new ones obey the same inheritance. Update the existing page map and
user-facing documentation in the merge.

### 3. Scope-correct search and navigation state (P0, after 2)

**Owner:** app/platform pair. Files: `settings/nav_groups.rs`,
`settings/mod.rs`, `settings/session.rs`, `plinth-platform/src/ui.rs`,
`plinth-platform/src/input.rs`, `settings_window/nav.rs`, `commands.rs`,
`scroll.rs`, `update.rs`, and `app/settings_session/mod.rs`.

Introduce a pure search description and stable result destination according
to section 4. Create descriptions from the app’s actual scope/page data
without constructing native controls or requesting item previews. Build
the matching and ranking functions independent of HWND, then connect existing
search box and result list to them. Keep active group expansion and scope
page memory in session state, rather than clearing global group state on a
hit. Implement keyboard selection/reveal using the existing event path.
Ensure form refresh handles a stale result gracefully. The visual redesign
in packet 5 can reuse these search data and model; ship corrected results
in the current rail first.

**Done when:** tests include no spaces, a normal space and a OneDrive lens,
two identically named spaces, a lens with nonpreset filter choices, the
same field in multiple scopes, deleted scope, inherited and locked field,
duplicate Effect labels, a misspelled/nonmatching query, and a text value
that must not be indexed. Navigation returns the correct scope, page and
field without changing data. Ctrl+F, arrows, Enter and Escape work with a
draft, and a result for a disabled row reaches its explanation. Measure
search on many spaces with a large lens, respecting the engineering event
budget, without requesting item facts/icons or refreshing the desktop.

### 4. Authoritative session status (P0, after P60b/P60c)

**Owner:** app worker with a senior reviewer. Files: `settings/session.rs`,
`settings/apply.rs`, `settings/backup.rs`, `app/settings_session/`,
`plinth-platform/src/ui.rs`, `settings_window/build.rs`, `update.rs`,
`paint.rs`. Complete or depend on the outstanding P60 work first.

Use the existing saved snapshots/baseline and field-scoped merges to derive
the footer state in section 5. Expose status as form data and render it in
the command bar, updating only when the state changes. Use the existing
error/alert path for details plus the persistent failed state. Ensure value
updates and disabled Apply are coherent even when a user manually restores
the old value. If a hotkey is invalid, show its note and navigate/focus the
invalid field after failed Apply. Preserve retry/Cancel and successful Apply
baseline semantics. Format the status based on the actual timing of effects.

**Done when:** windowless tests cover clean, edit, revert-to-baseline,
success, failure/retry/Cancel, import and export of preview, external
same-field and different-field edits, loss of a selected scope, and
immediate actions. Existing P60/P64 and D50 acceptance remain true.
Automated native tests assert footer and Apply enablement track the form.

### 5a. Adaptive geometry and control reflow (P0, after 4)

**Owner:** senior platform worker. Files: `settings_window/build.rs`,
`mod.rs`, `header.rs`, `field.rs`, `cards.rs`, `scroll.rs`, `update.rs`,
`title.rs`, `settings_cards.rs`, `page_scroll.rs` and shared DPI helpers.

Define a pure layout calculation given work area/client size, DPI, measured
text metrics and field/card descriptions. Derive the window size and pane
rects exactly as in section 3. Keep measured row geometry as data used by
both control placement and card/hairline paint. Move title/command bar and
adjust scrolling when content or viewport changes. Add resizable window
styles and handle resize/DPI events using existing per-monitor helpers.
Preserve active edit state, focus and scroll. Reposition existing controls
for ordinary layout changes. Recreate fonts only on relevant DPI/font
changes and follow platform ownership/reentrancy rules. Split layout logic
along its seam where needed to stay within the file-size guard.

**Done when:** pure geometry tests cover each breakpoint and transitions
in both directions, irregular/small work areas, 96/144/192 DPI, long labels,
long notes, footer wrapping and scrollbar reservation. No overlapping,
negative or off-screen rects for supported areas; page height, scroll range
and card bounds agree. Native tests simulate resize, DPI and note update,
then check active input and Apply controls remain available. Use the human
matrix below for actual monitor changes and visual polish.

### 5b. Adaptive navigation and interaction finish (P1, after 3/5a)

**Owner:** platform worker. Files: `settings_window/nav.rs`, `build.rs`,
`header.rs`, `scroll.rs`, `paint.rs`, `update.rs`, `mod.rs`, `ui.rs`.

Implement wide, compact and narrow navigation using the geometry from 5a.
Reuse list controls and selection model from existing nav; add the compact
scope selector and narrow panel with a single shared destination path.
Search spans the top in wide/compact. No duplicate state for page and scope.
Provide explicit labels to distinguish application/shared scopes and
individual objects. Add readable focus states, type labels, and accessible
marked-state description. Use native fonts, wrap text, pair input labels,
correct unit display, preserve the scrollbar and action behavior from
section 3. Finish the visual quality of header and compact command bar.

**Done when:** a resizable window can switch modes without losing the query,
current scope/page, collapsed groups, focus, or pending edit text; keyboard
and mouse navigation are equivalent, with no hidden focus trap. Test empty
scopes, duplicate/long names and many spaces, and a group whose destination
is selected while collapsed. Confirm native control text/scroll and DPI
measurements; see human matrix.

### 6a. Inheritance and actionable availability (P1, after 2/5a)

**Owner:** app/platform pair. Files: `settings/setting.rs`, `settings/mod.rs`,
`look_pages.rs`, `config_pages.rs`, conditionally `fold_fields.rs`,
`view_fields.rs`, `pages.rs`, `ui.rs`, `input.rs`, `settings_window/header.rs`,
`disabled.rs`, `update.rs`, `commands.rs`, `app/settings_session/mod.rs`.

Implement typed availability and inheritance status/actions from section 4.
Derive state from the current actual scope and override. Use data-driven
actions for custom/follow and shared page navigation. Preserve the existing
command handlers for toggling overrides, using the page to select the right
kind. Apply the same reason mechanism to restrictions, including desktop
lock, and route typed page links through the search destination path without
any fake field event. Keep data-only types in the app/UI boundary and Win32
painting in the platform. Add guard coverage for newly required reasons.

**Done when:** tests demonstrate independent look/folding/animation flags,
correct copy and enablement for each, theme-selection customization,
Copy shared look vs Follow All spaces, desktop lock, presets, OS animation,
and disabled dependent controls. Following All spaces can be previewed,
canceled and applied independently, preserving concurrent committed edits.
A shared settings link preserves the draft and goes to the corresponding
page. Marked rows describe actual customized components.

### 6b. Overview and safe space management (P1, after 6a)

**Owner:** app/platform pair. Files: `settings/mod.rs`, `nav_groups.rs`,
`pages.rs`, `ids.rs`, `session.rs`, `app/settings_session/mod.rs`,
`ui.rs`, `input.rs`, `settings_window/header.rs`, `commands.rs`, and the
existing desktop lock gate. Append Overview, implement its cards and
actions defined in section 2, wire buttons through `ButtonAction` or typed
navigation actions, and use the existing identity and deletion paths.
Adapt header actions to keyboard/native button events. Keep header
double-click shortcuts available. Remove the old prominent delete button
only when Overview exposes the replacement. Desktop lock greys the same
actions that the app refuses. For file-bearing spaces, preserve existing
confirmation and data recovery semantics. An empty space’s explicit
Settings delete confirms before removal. A removed lens is labeled
appropriately, and deleting one leaves folder contents alone.

**Done when:** app/guard tests cover all new buttons, normal/lens and empty
states, locked/unlocked commands, deletion fallback, opening Overview and
explicit entry-point routes. Rename/icon changes remain immediate and
undoable to the extent supported today; Cancel preserves immediate actions.
Keyboard access and confirm/cancel are verified by a human.

### 7. Settings accessibility completion (P1, after 1b/5b/6b)

**Owner:** platform worker/tester with M7 accessibility review. Files:
`settings_window/field.rs`, `nav.rs`, `header.rs`, `preview.rs`, `paint.rs`,
`scroll.rs`, `commands.rs`, `ui.rs`, `input.rs`, and shared dialog/accessibility
helpers. Implement the keyboard/focus and accessible names, roles, states
and relationships in section 3. Keep the native control implementations
where possible. Expose the loaded Items preview and its explicit actions
through keyboard-accessible controls, reusing the current preview data and
operations. Use stable item identities for actions if a preview is refreshed
while focused. High contrast follows system colors and preserves a visible
selection and focus, including for custom owner-drawn UI.

**Done when:** an automation check enumerates names/roles/states for
controls, moves focus between groups and fields, reaches the last field on
a long page, and invokes preview actions against scratch fixtures through
the existing event paths. Human verifies Narrator and Windows contrast
themes, keyboard-only flows, visible focus, and Windows text scaling as
specified below. No file action bypasses the model gate or confirmation.

### 8a. Theme selection clarity (P1, after 1a/2/6a)

**Owner:** app/platform pair. Files: `settings/look_pages.rs`,
`settings/apply.rs`, `settings/session.rs`, `app/settings_session/mod.rs`,
theme catalog/pack code in `plinth-config`, `ui.rs`, `settings_window/field.rs`.
Add current-match and origin information using the existing theme list and
comparison logic. Use file action labels specified above; preserve field ids
and choice index mapping, including the no-selection item. Represent origin
in display metadata rather than modifying a pack’s on-disk format. Test
built-in/custom duplicate names, shared/custom scope, custom mismatch,
load/save/restore, per-space typography, accent changes, and Cancel.

**Done when:** picker always identifies current match or Custom look,
displaying the selected entry’s correct origin; applying and canceling each
theme gives the same model effects as the prior picker; no theme is loaded
by merely opening the dropdown or moving focus to it. Confirm visually in
light/dark and with built-in themes.

### 8b. Representative theme preview (P2, after 8a/5a)

**Owner:** senior renderer/platform worker. Files: `settings/look_pages.rs`,
`settings/mod.rs`, app scene construction under `scene/`, platform `ui.rs`,
`settings_window/field.rs`, `preview.rs`, rendering under `render/d2d/`.
Design the data seam as a read-only sample scene using the existing painter
and synthetic items, following section 6. Implement a preview field/control
whose content updates independently of the live item preview, with bounded
caching and geometry. The app describes the sample; the platform draws it.
Use the existing renderer/paint-cache patterns, and do not add shell item
lookups or stored objects. Avoid adding a second look renderer. Add a
windowless image/scene test that verifies the sample changes for a theme
change and that the same staged appearance is passed as used by the desktop.

**Done when:** use Settings with no spaces, or with multiple individual
overrides, and the sample reflects the active scope, Windows accent, and
typography. Its rendering stays responsive, no real paths/items are shown,
and Cancel restores the actual desktop. Human verifies all material
fallbacks, light/dark, visual quality, DPI, and representative D55 presets.

### 9. Operation status and backup clarity (P1, after 1a/4 and P64)

**Owner:** app worker. Files: `settings/config_pages.rs`, `settings/backup.rs`,
`app/settings_backup.rs`, `app/update.rs`, `app/settings_session/` and
`ui.rs` for status data. Implement section 6 using the current updater
transition/status model after P64. Update form data when actual operations
change state; do not poll updater in the Settings renderer. Format last
check from actual known timestamps, distinguishing a failure. Expose
selectable product version and copyable config location via existing native
clipboard routes. Separate import/export and reset, show pending backup
name in session status, retain the existing migration, validation and atomic
Apply/backup logic. No new file format or update scheduler.

**Done when:** tests exercise check start/success/error, installed vs
portable/unconfigured, download/ready states as supported, and update
preferences changing during a check. Import/reset status and Cancel, invalid
pack, failed backup, failed Apply and export of pending draft are tested.
Verify the About page credits remain generated from ICON_SETS and the
backup’s exclusions and next-Apply effect are visible.

## 8. Acceptance and human verification

Automated checks should test model/form behavior without a live desktop,
plus existing native window test seams for focus, geometry and controls.
Run the project gates before each commit and relevant scratch-profile
scripts documented in [TOOLS](TOOLS.md). Keep tests and verification specific
to a packet, and add regression tests where current tests cannot cover its
new logic. No task should depend on screenshots generated from guesses
about Windows rendering. The following human checks complement section V in
TASKS and must remain **[needs human]** until performed.

| Scenario | Expected |
|---|---|
| New profile with no spaces; then create a space and a lens | Plinth and All spaces are obvious; the individual scopes and their types appear; each page and creation default can be reached. |
| 20 spaces, including duplicate and long names, offline lens and OneDrive lens | Scroll/filter and keyboard-select scopes; the intended space highlights. Names/context are complete on hover or through Narrator. Search never opens a different scope with a similar name. |
| 100%, 125%, 150%, 200% DPI, 1920×1080 and 1366×768; 640×360 logical test work area | Window fits work area and footer stays visible; transitions wide/compact/narrow are coherent. Long pages scroll, no overlaps, no clipped essential text. Resize/maximize/restore with a dirty field. |
| Move window between mixed-DPI monitors, including vertically offset monitors, then change scale or work area | Font/control sizes and cards relayout; window stays within work area; no stale lines, focus loss, or discarded draft. |
| Light, dark, Windows contrast themes, larger text and pseudo-language | Active rows, disabled reasons, focus rings, links, status, icons, values and scrollbar remain legible. Long dynamic messages wrap and update. |
| Shared appearance, one look override, a folding override, an animation override | Each banner and Overview describes the correct independent state; customize, copy shared look, follow shared and theme load affect the intended component; change scopes while dirty; Cancel and Apply behave as described. |
| Keyboard-only search “login”, “opacity”, “duration”, “OneDrive”, “export” | Matching result includes correct full context; arrows/Enter select and focus/reveal; Escape clears; invoke search from elsewhere without accidentally applying or canceling; disabled search result explains the reason. |
| Keyboard-only identity, Items and management actions, with Narrator | Names, types, roles, selection, expanded state, numeric units, availability, values and footer are announced. Rename/icon/add/remove/delete are reachable and use correct confirmations. No keyboard trap in nav panel, modal dialog or preview. |
| Change color and hotkey, switch pages/scopes, make an independent menu edit/drop, Apply with writable/read-only scratch config | Live preview and footer agree; ordinary save keeps committed state, failed Apply leaves draft and actual error visible; retry works; Cancel reverts only pending changes and keeps immediate actions. |
| Desktop lock on/off while Settings is open | Correct action availability/reason follows lock; restricted operation cannot be invoked through keyboard, search or header shortcuts incorrectly. Appearance and permitted operations remain usable. |
| Theme change across several built-in and saved themes | Current-match state, Theme sample and actual desktop agree within material limits; origin/duplicate names distinguish entries; restore/copy/follow/Cancel have the promised scope. |
| Import, reset, export, update check in installed/portable or unconfigured build | Status reflects actual operation, backup scope is clear, user sees existing system-side-effect confirmation on applicable imports and a recoverable previous config on successful backup Apply. |
| Wheel, keyboard scroll, Tab and Shift+Tab through longest pages | D26 behavior preserved for closed/open drop-downs and sliders; focus reveals the field; cards/lines scroll together; footer remains on-screen. |

### Task-oriented UX validation

With at least five people unfamiliar with the Settings layout, give them
the following tasks using a scratch configuration, without telling them a
page name. Have them think aloud and identify what will happen before Apply
or Cancel. These are proposed design targets, not current measured results.

- Change Plinth’s interface to dark mode, leaving the spaces’ appearance at
  its prior value.
- Choose a desktop-wide theme; make only the Work space’s title bar a
  different color; then return it to shared appearance.
- Make a new lens default to Details and keep an already-created lens as it
  is.
- Find and change the folding delay for a single space, then locate the
  app-wide animation effects and explain which preference applies where.
- Find the difference between hiding a space’s names and hiding it from
  screen capture. Turn on temporary privacy and explain what Cancel does.
- Change an appearance setting, export the settings, and cancel the draft.
  Explain which of the exported file, desktop look and items will remain.

Target at least four of five participants completing each task without help,
locating common settings in 30 seconds or less for the median participant,
and every participant correctly predicting whether the tested action is
temporary, staged or immediate before finalizing it. Record navigation
errors and misleading labels as evidence for revisions, with the exact app
commit and build environment. Run the same tasks before and after the
redesign where possible. Report actual outcomes instead of claiming a gain
from the implementation alone.

## 9. Maintainer decisions requested

Approval of this proposal supplies the currently undecided UX specifications
needed to schedule the packets. In particular, record these changes to
existing decisions when approved:

- D26 retains the scope model but gains adaptive geometry, component-based
  appearance pages, Overview and explicit keyboard identity actions. The
  scope selection/nav behavior and search destinations become stable and
  scope-specific. Wheel behavior and the existing live preview stay as
  documented.
- D26/D16 move the Settings delete operation into Overview, with consistent
  confirmation and lock-aware availability; direct menu behavior is unchanged.
- D47/D50 keep transaction semantics and define the displayed draft and
  restriction states. Complete P60 before deriving precise dirty state.
- D55 uses the existing theme catalog for current match and origin and gains
  the proposed illustrative preview. It does not change the theme format.
- M7’s accessibility milestone gains the concrete Settings control and
  keyboard acceptance criteria. P64 supplies the source of truth for visible
  updater status.

The priority sequence is packets 1a, 1b, 2–4 and 5a first (with the P60 dependency
for 4); 5b, 6a and 6b next; then 7, 8a and 9, with 8b as an independent
visual enhancement after its dependencies. Parallel work is possible when
packets do not overlap the same page builders or native window layout code.
The Settings redesign is accepted once the implementation packets, automated
gates, and corresponding human verification have been completed.
