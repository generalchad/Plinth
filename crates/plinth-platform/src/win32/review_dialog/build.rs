//! Lays out the review window and creates its controls.

use plinth_core::review::ReviewLayout;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::Controls::{
    BST_CHECKED, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_CHECKBOXES, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_NOCOLUMNHEADER, LVS_REPORT, LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS,
    LVS_SINGLESEL, WC_COMBOBOXW, WC_LISTBOXW, WC_LISTVIEWW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, BS_PUSHLIKE, CBS_DROPDOWNLIST, SendMessageW,
    WINDOW_EX_STYLE, WS_GROUP, WS_TABSTOP, WS_VSCROLL,
};
use windows::core::{PCWSTR, w};

use crate::win32::dialog::{self, ControlSpec, ID_CANCEL};
use crate::win32::dialog_controls::{
    self, BUTTON_GAP, BUTTON_HEIGHT, BUTTON_WIDTH, COMMAND_BAR_PAD_Y, DIALOG_MARGIN,
};
use crate::win32::rail;

use super::pictures::Canvas;
use super::{ID_CONFIRM, ID_ENTRIES, ID_GROUPS, ID_LIST, ID_TABS, ID_VIEW, ReviewState};

const INTRO_HEIGHT: i32 = 40;
const TAB_HEIGHT: i32 = 32;
/// The drop-down of views while it is closed, how far it drops, and the word
/// before it.
const VIEW_HEIGHT: i32 = 24;
const VIEW_DROP: i32 = 260;
const VIEW_LABEL_WIDTH: i32 = 40;
/// The width of each list of choices.
const RAIL_WIDTH: i32 = 200;
/// How much of its pane's height the picture of the space takes, in percent.
const SPACE_SHARE: i32 = 45;
/// The room between the note and the frame around it.
const NOTE_INSET: i32 = 12;
/// SS_NOPREFIX, SS_CENTERIMAGE, SS_OWNERDRAW, and SS_EDITCONTROL, which breaks
/// a path too long for its line (WinUser.h).
const SS_NOPREFIX: u32 = 0x80;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_OWNERDRAW: u32 = 0x0D;
const SS_EDITCONTROL: u32 = 0x2000;

/// A control's x, y, width, and height.
type Bounds = (i32, i32, i32, i32);

/// Where the parts of the window over its command bar go.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Places {
    intro: Bounds,
    /// The lists of choices, when the review has any.
    rails: Option<[Bounds; 2]>,
    /// The picture of the space, over the rest of its pane, when there are
    /// choices to look through.
    space: Option<Bounds>,
    list: Bounds,
    /// The word before the drop-down of views, and that drop-down, when there
    /// are choices to look through.
    view: Option<[Bounds; 2]>,
    /// What the layout tabs share, when there are layouts to choose from.
    tabs: Option<Bounds>,
    desktop: Bounds,
}

impl Places {
    /// For a window `width` wide with its command bar at `bar_top`, where `s`
    /// scales 96-DPI units.
    fn new(
        (width, bar_top): (i32, i32),
        (choices, layouts): (bool, bool),
        s: impl Fn(i32) -> i32,
    ) -> Self {
        let margin = s(DIALOG_MARGIN);
        let intro = (margin, margin, width - 2 * margin, s(INTRO_HEIGHT));
        let mut top = margin + s(INTRO_HEIGHT) + s(8);
        let bottom = (bar_top - margin).max(top + 1);
        let mut left = margin;
        let rails = choices.then(|| {
            [(); 2].map(|()| {
                let rail = (left, top, s(RAIL_WIDTH), bottom - top);
                left += rail.2 + margin;
                rail
            })
        });
        let pane = (width - margin - left).max(1);
        let space = choices.then(|| {
            let space = (left, top, pane, (bottom - top) * SPACE_SHARE / 100);
            top += space.3 + margin;
            space
        });
        let list = (left, top, pane / 2 + margin, (bottom - top).max(1));
        let beside = left + list.2 + margin;
        let beside_width = (width - margin - beside).max(1);
        let view = choices.then(|| {
            let (label, height) = (s(VIEW_LABEL_WIDTH), s(VIEW_HEIGHT));
            let word = (beside, top, label, height);
            let drop_down = (beside + label, top, (beside_width - label).max(1), height);
            top += height + s(8);
            [word, drop_down]
        });
        let tabs = layouts.then(|| {
            let tabs = (beside, top, beside_width, s(TAB_HEIGHT));
            top += tabs.3 + s(8);
            tabs
        });
        Self {
            intro,
            rails,
            space,
            list,
            view,
            tabs,
            desktop: (beside, top, beside_width, (bottom - top).max(1)),
        }
    }
}

fn rect_of((x, y, width, height): Bounds) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

/// Creates the intro, the lists of choices, the check list and the note in its
/// place, the views, the layout tabs, the pictures, and the command bar's summary and buttons.
pub(super) unsafe fn build(window: HWND, state: &mut ReviewState, client: (i32, i32), intro: &str) {
    let s = |value| state.chrome.s(value);
    let font = state.chrome.font;
    let bar_top = dialog_controls::command_bar_top(client.1, &state.chrome);
    let (has_choices, has_layouts, chosen) = {
        let review = state.review.borrow();
        let layout = review.stage().layout;
        (review.choices().is_some(), review.home().is_none(), layout)
    };
    let places = Places::new((client.0, bar_top), (has_choices, has_layouts), s);
    let tab = WS_TABSTOP.0;
    // SAFETY: every control is a child of our live window.
    unsafe {
        let make = |class: PCWSTR, text: &str, style: u32, bounds: Bounds, id: usize| {
            dialog::control(
                font,
                window,
                ControlSpec {
                    class,
                    text,
                    style,
                    ex_style: WINDOW_EX_STYLE(0),
                    bounds,
                    id,
                },
            )
        };
        let label = w!("Static");
        let push = w!("Button");
        let canvas = |text: &str, bounds: Bounds| {
            let control = make(label, text, SS_OWNERDRAW, bounds, 0);
            Canvas::new(control, (bounds.2, bounds.3))
        };
        make(label, intro, SS_NOPREFIX, places.intro, 0);
        if let Some(rails) = places.rails {
            for (bounds, id) in rails.into_iter().zip([ID_GROUPS, ID_ENTRIES]) {
                if let Some(list) = make(WC_LISTBOXW, "", rail::STYLE | WS_GROUP.0, bounds, id) {
                    rail::set_row_height(list, state.chrome.dpi);
                    state.rails.push(list);
                }
                state.frames.push(rect_of(bounds));
            }
        }
        if let Some(bounds) = places.space {
            state.space = canvas("Preview of the space", bounds);
        }
        let list_style = LVS_REPORT
            | LVS_NOCOLUMNHEADER
            | LVS_SHOWSELALWAYS
            | LVS_SINGLESEL
            | LVS_SHAREIMAGELISTS
            | tab
            | WS_GROUP.0;
        state.list = make(WC_LISTVIEWW, "", list_style, places.list, ID_LIST);
        state.frames.push(rect_of(places.list));
        if let Some(list) = state.list {
            let style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
            SendMessageW(
                list,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                Some(WPARAM(style as usize)),
                Some(LPARAM(style as isize)),
            );
            dialog_controls::color_list(list, state.chrome.colors);
        }

        if has_choices {
            let (left, top, width, height) = places.list;
            let inset = s(NOTE_INSET);
            let bounds = (
                left + inset,
                top + inset,
                (width - 2 * inset).max(1),
                (height - 2 * inset).max(1),
            );
            state.note = make(label, "", SS_NOPREFIX | SS_EDITCONTROL, bounds, 0);
        }

        if let Some([word, (left, top, width, _)]) = places.view {
            make(label, "View", SS_NOPREFIX | SS_CENTERIMAGE, word, 0);
            state.view = make(
                WC_COMBOBOXW,
                "",
                CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | tab | WS_GROUP.0,
                (left, top, width, s(VIEW_DROP)),
                ID_VIEW,
            );
        }

        if let Some((left, top, width, height)) = places.tabs {
            let count = ReviewLayout::ALL.len() as i32;
            let at = |index: i32| left + width * index / count;
            for (index, layout) in ReviewLayout::ALL.into_iter().enumerate() {
                let place = index as i32;
                let first = if index == 0 { WS_GROUP.0 | tab } else { 0 };
                let control = make(
                    push,
                    layout.name(),
                    (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32 | first,
                    (at(place), top, at(place + 1) - at(place), height),
                    ID_TABS + index,
                );
                if let Some(control) = control
                    && layout == chosen
                {
                    SendMessageW(
                        control,
                        BM_SETCHECK,
                        Some(WPARAM(BST_CHECKED.0 as usize)),
                        None,
                    );
                }
            }
        }
        state.desktop = canvas("Preview of your desktop", places.desktop);

        state.command_bar_top = bar_top;
        let margin = s(DIALOG_MARGIN);
        let buttons_y = bar_top + s(COMMAND_BAR_PAD_Y);
        let size = (s(BUTTON_WIDTH), s(BUTTON_HEIGHT));
        let cancel_x = client.0 - margin - size.0;
        let confirm_x = cancel_x - s(BUTTON_GAP) - size.0;
        state.summary = make(
            label,
            "",
            SS_NOPREFIX | SS_CENTERIMAGE,
            (margin, buttons_y, confirm_x - 2 * margin, size.1),
            0,
        );
        state.confirm = make(
            push,
            "Apply",
            BS_PUSHBUTTON as u32 | tab | WS_GROUP.0,
            (confirm_x, buttons_y, size.0, size.1),
            ID_CONFIRM,
        );
        state.cancel = make(
            push,
            "Cancel",
            BS_PUSHBUTTON as u32 | tab,
            (cancel_x, buttons_y, size.0, size.1),
            ID_CANCEL,
        );
    }
}

#[cfg(test)]
mod tests {
    use plinth_core::geometry::Rect;

    use super::*;

    fn rect((x, y, width, height): Bounds) -> Rect {
        Rect::new(x, y, width, height)
    }

    #[test]
    fn the_parts_fill_the_window_and_never_overlap() {
        // The window's own size, and what a small screen leaves of it.
        for (width, bar_top) in [(1140, 642), (900, 420)] {
            for choices in [false, true] {
                for layouts in [false, true] {
                    let places = Places::new((width, bar_top), (choices, layouts), |v| v);
                    let mut parts = vec![places.intro, places.list, places.desktop];
                    parts.extend(places.rails.into_iter().flatten());
                    parts.extend(places.space);
                    parts.extend(places.view.into_iter().flatten());
                    parts.extend(places.tabs);
                    assert_eq!(places.rails.is_some(), choices);
                    assert_eq!(places.view.is_some(), choices);
                    assert_eq!(places.tabs.is_some(), layouts);
                    let body = Rect::new(0, 0, width, bar_top).inset(DIALOG_MARGIN);
                    for (index, &part) in parts.iter().enumerate() {
                        assert_eq!(rect(part).union(body), body, "{part:?} of {places:?}");
                        for &other in &parts[index + 1..] {
                            assert!(!rect(part).intersects(rect(other)), "{places:?}");
                        }
                    }
                    assert_eq!(rect(places.desktop).right(), body.right());
                    assert_eq!(rect(places.desktop).bottom(), body.bottom());
                }
            }
        }
    }
}
