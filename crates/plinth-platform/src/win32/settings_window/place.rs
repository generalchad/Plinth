//! Gives a page's controls their places, for the page's width and DPI: when
//! the page is first shown, when the window is resized or moves to a monitor
//! with another DPI, and when a text on it changes.
//!
//! A page is laid out in content coordinates and then moved up by how far it
//! is scrolled, as `scroll.rs` expects.

use plinth_core::geometry::Rect;

use super::build::Builder;
use super::cards::PageCards;
use super::scroll::set_bar;
use super::*;
use crate::page_scroll::{PageScroll, ScrollInput};
use crate::settings_cards::{
    CARD_GAP, CARD_PADDING_X, CARD_PADDING_Y, DESCRIPTION_GAP, ROW_SEPARATOR_GAP, card_plan,
};
use windows::Win32::UI::WindowsAndMessaging::{SWP_NOMOVE, SWP_NOREDRAW};

/// Field layout units, at 96 DPI. `EDGE` is the room beside the cards.
pub(super) const EDGE: i32 = 16;
const PAGE_PADDING: i32 = 8;
const LABEL_GAP: i32 = 12;
const ROW_HEIGHT: i32 = 28;
const HEADING_GAP: i32 = 10;
const HEADING_HEIGHT: i32 = 28;
const HEADING_ADVANCE: i32 = 34;
const NOTE_GAP: i32 = 10;
/// A drop-down's height includes its open list.
const COMBO_HEIGHT: i32 = 240;
/// A row with a control beside its label, and one with a check box.
const CONTROL_ADVANCE: i32 = 38;
const TOGGLE_ADVANCE: i32 = 34;
/// The check box itself and the gap to its text.
const CHECK_WIDTH: i32 = 20;
const VALUE_WIDTH: i32 = 52;
const SLIDER_INSET: i32 = 6;
const VALUE_GAP: i32 = 4;
const EDIT_TOP: i32 = 2;
const EDIT_HEIGHT: i32 = 24;
const MARKS_GAP: i32 = 14;
const SWATCH_SIZE: i32 = 26;
const SWATCH_GAP: i32 = 12;
const COLOR_VALUE_WIDTH: i32 = 96;
const BUTTON_MIN_WIDTH: i32 = 120;
const BUTTON_PADDING: i32 = 32;
const BUTTON_HEIGHT: i32 = 30;
const BUTTON_ADVANCE: i32 = 40;
const BUTTON_GAP: i32 = 8;
const PREVIEW_GAP: i32 = 10;
/// A narrower row puts its label above its control.
const SIDE_BY_SIDE_FROM: i32 = 340;
const STACKED_LABEL: i32 = 24;

/// Where a page's controls go, in content coordinates.
struct PagePlan {
    moves: Vec<(HWND, Rect)>,
    cards: PageCards,
    height: i32,
}

/// What a page was laid out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PlacedFor {
    page: Rect,
    column: (i32, i32),
    dpi: u32,
}

/// One field's row while it is being placed.
struct Row<'a> {
    page: HWND,
    field: &'a Field,
    controls: &'a FieldControls,
    x: i32,
    y: i32,
    width: i32,
}

impl Builder {
    /// Lays out `fields` in a column of `width` pixels from `left`.
    unsafe fn plan_page(
        &self,
        page: HWND,
        fields: &[Field],
        controls: &[FieldControls],
        (left, width): (i32, i32),
    ) -> PagePlan {
        let s = |value| self.s(value);
        let mut moves = Vec::new();
        let mut cards = PageCards::default();
        let mut y = s(PAGE_PADDING);
        let mut card_top = 0;
        // Where the next of a run of buttons goes, and the row's top.
        let mut beside: Option<(i32, i32)> = None;
        for ((field, controls), placement) in fields.iter().zip(controls).zip(card_plan(fields)) {
            let inset = match placement.role {
                Role::Heading => s(EDGE),
                Role::Row | Role::Description => s(EDGE + CARD_PADDING_X),
            };
            let (x, room) = (left + inset, (width - 2 * inset).max(0));
            let bare_button =
                matches!(&field.kind, FieldKind::Button { .. }) && field.label.is_empty();
            let button_width = match &field.kind {
                FieldKind::Button { caption } if bare_button => self.button_width(page, caption),
                _ => 0,
            };
            let shared = beside.filter(|(next, _)| {
                bare_button && !placement.opens_card && next + button_width <= x + room
            });
            if let (Some((next, top)), Some(button)) = (shared, controls.main) {
                moves.push((button, Rect::new(next, top, button_width, s(BUTTON_HEIGHT))));
                beside = Some((next + button_width + s(BUTTON_GAP), top));
            } else {
                if placement.opens_card {
                    card_top = y;
                    y += s(CARD_PADDING_Y);
                } else if placement.role == Role::Row {
                    y += s(ROW_SEPARATOR_GAP);
                    let line = y - s(ROW_SEPARATOR_GAP) / 2;
                    cards.hairlines.push(Rect::new(x, line, room, 1));
                } else if placement.role == Role::Description && !field.label.is_empty() {
                    y += s(DESCRIPTION_GAP);
                }
                let row = Row {
                    page,
                    field,
                    controls,
                    x,
                    y,
                    width: room,
                };
                beside = bare_button.then(|| (x + button_width + s(BUTTON_GAP), y));
                // SAFETY: sizes controls of our own live page.
                y += unsafe { self.place_field(&row, &mut moves) };
            }
            if placement.closes_card {
                y += s(CARD_PADDING_Y);
                let card_width = (width - 2 * s(EDGE)).max(0);
                let card = Rect::new(left + s(EDGE), card_top, card_width, y - card_top);
                cards.cards.push(card);
                y += s(CARD_GAP);
            }
        }
        PagePlan {
            moves,
            cards,
            height: y + s(PAGE_PADDING),
        }
    }

    fn button_width(&self, page: HWND, caption: &str) -> i32 {
        let text = self.text_width(page, caption);
        (text + self.s(BUTTON_PADDING)).max(self.s(BUTTON_MIN_WIDTH))
    }

    /// Places one field's controls and returns the height they take.
    unsafe fn place_field(&self, row: &Row<'_>, moves: &mut Vec<(HWND, Rect)>) -> i32 {
        let s = |value| self.s(value);
        let &Row { page, x, width, .. } = row;
        let controls = row.controls;
        let mut put = |control: Option<HWND>, x, y, width: i32, height| {
            moves.extend(control.map(|each| (each, Rect::new(x, y, width.max(0), height))));
        };
        match &row.field.kind {
            FieldKind::Heading => {
                let gap = if row.y > s(EDGE) { s(HEADING_GAP) } else { 0 };
                put(controls.label, x, row.y + gap, width, s(HEADING_HEIGHT));
                return gap + s(HEADING_ADVANCE);
            }
            FieldKind::Note => {
                // A note that is empty for now, such as a hotkey's error, takes
                // no room until it has a text, which places the page again.
                if row.field.label.is_empty() {
                    put(controls.label, x, row.y, width, 0);
                    return 0;
                }
                let height = self.text_height(page, &row.field.label, width);
                put(controls.label, x, row.y, width, height);
                return height + s(NOTE_GAP);
            }
            FieldKind::Toggle { .. } => {
                let text = width - s(CHECK_WIDTH);
                let height = self.text_height(page, &row.field.label, text);
                let height = height.max(s(ROW_HEIGHT));
                put(controls.main, x, row.y, width, height);
                return height + s(TOGGLE_ADVANCE - ROW_HEIGHT);
            }
            FieldKind::SpacePreview(_) => {
                let height = s(super::preview::PREVIEW_HEIGHT);
                put(controls.main, x, row.y, width, height);
                return height + s(PREVIEW_GAP);
            }
            FieldKind::Button { caption } if row.field.label.is_empty() => {
                let button = self.button_width(page, caption).min(width);
                put(controls.main, x, row.y, button, s(BUTTON_HEIGHT));
                return s(BUTTON_ADVANCE);
            }
            FieldKind::Choice { .. }
            | FieldKind::Slider { .. }
            | FieldKind::Color { .. }
            | FieldKind::Text { .. }
            | FieldKind::Button { .. } => {}
        }

        // The rest have a label beside the control, or above it where the
        // row is narrow or the label too long.
        let label = width * 2 / 5;
        let needs = self.text_width(page, &row.field.label);
        let beside = width >= s(SIDE_BY_SIDE_FROM) && needs <= label;
        let (x, y, room) = if beside {
            put(controls.label, x, row.y, label, s(ROW_HEIGHT));
            let taken = label + s(LABEL_GAP);
            (x + taken, row.y, width - taken)
        } else {
            put(controls.label, x, row.y, width, s(STACKED_LABEL));
            (x, row.y + s(STACKED_LABEL), width)
        };
        let advance = match &row.field.kind {
            FieldKind::Slider {
                min, max, marks, ..
            } => {
                let slider_x = x - s(SLIDER_INSET);
                let slider_width = room - s(VALUE_WIDTH);
                let value_x = x + room - s(VALUE_WIDTH) + s(VALUE_GAP);
                put(controls.main, slider_x, y, slider_width, s(ROW_HEIGHT));
                put(
                    controls.value_edit,
                    value_x,
                    y + s(EDIT_TOP),
                    s(VALUE_WIDTH),
                    s(EDIT_HEIGHT),
                );
                put(
                    controls.value_text,
                    value_x,
                    y,
                    s(VALUE_WIDTH),
                    s(ROW_HEIGHT),
                );
                if let (Some(slider), false) = (controls.main, marks.is_empty()) {
                    // SAFETY: a live trackbar of this window.
                    let spans = unsafe {
                        size(slider, slider_width, s(ROW_HEIGHT));
                        self.mark_places(page, slider, slider_x, (*min, *max), marks)
                    };
                    let top = y + s(ROW_HEIGHT);
                    for (label, (x, width)) in controls.marks.iter().zip(spans) {
                        put(Some(*label), x, top, width, s(MARK_LABEL_HEIGHT));
                    }
                    s(ROW_HEIGHT + MARK_LABEL_HEIGHT + MARKS_GAP)
                } else {
                    s(CONTROL_ADVANCE)
                }
            }
            FieldKind::Color { .. } => {
                let side = s(SWATCH_SIZE);
                let top = y + (s(ROW_HEIGHT) - side) / 2;
                put(controls.main, x, top, side, side);
                let text_x = x + side + s(SWATCH_GAP);
                let text_width = s(COLOR_VALUE_WIDTH);
                put(controls.value_text, text_x, y, text_width, s(ROW_HEIGHT));
                s(CONTROL_ADVANCE)
            }
            FieldKind::Text { .. } => {
                put(controls.main, x, y + s(EDIT_TOP), room, s(EDIT_HEIGHT));
                s(CONTROL_ADVANCE)
            }
            FieldKind::Button { caption } => {
                let button = self.button_width(page, caption).min(room);
                put(controls.main, x, y, button, s(BUTTON_HEIGHT));
                s(BUTTON_ADVANCE)
            }
            _ => {
                put(controls.main, x, y, room, s(COMBO_HEIGHT));
                s(CONTROL_ADVANCE)
            }
        };
        y - row.y + advance
    }

    /// Where the labels under `slider`'s tick marks go. Each is centered on
    /// the thumb position for its value, which the trackbar reports exactly
    /// (TBM_GETTHUMBRECT) rather than this code guessing its channel insets,
    /// and is as wide as its text, cut short only where it would run into the
    /// next label (`mark_spans`). Labels at the ends of the range are aligned
    /// inward so they stay inside the page.
    unsafe fn mark_places(
        &self,
        page: HWND,
        slider: HWND,
        slider_x: i32,
        (min, max): (i32, i32),
        marks: &[SliderMark],
    ) -> Vec<(i32, i32)> {
        // SAFETY: `slider` is a live trackbar of this window; the thumb rect
        // is a valid out-parameter for TBM_GETTHUMBRECT. Setting the position
        // reports no edit.
        unsafe {
            let position = SendMessageW(slider, TBM_GETPOS, None, None).0;
            // The trackbar only recomputes its thumb rect when the position
            // change is redrawn (wParam TRUE).
            let move_to = |value: isize| {
                SendMessageW(slider, TBM_SETPOS, Some(WPARAM(1)), Some(LPARAM(value)));
            };
            let wanted = marks
                .iter()
                .map(|mark| {
                    move_to(mark.value as isize);
                    let mut thumb = RECT::default();
                    let out = LPARAM(&raw mut thumb as isize);
                    SendMessageW(slider, TBM_GETTHUMBRECT, None, Some(out));
                    let width = self.text_width(page, &mark.label);
                    let x = if mark.value <= min {
                        thumb.left
                    } else if mark.value >= max {
                        thumb.right - width
                    } else {
                        (thumb.left + thumb.right - width) / 2
                    };
                    (slider_x + x, width)
                })
                .collect();
            move_to(position);
            mark_spans(wanted)
        }
    }
}

/// Slider mark labels as left edge and width, in order, each cut short where
/// the next one starts.
fn mark_spans(wanted: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    wanted
        .iter()
        .enumerate()
        .map(|(index, (x, width))| {
            let room = wanted
                .get(index + 1)
                .map_or(*width, |(next, _)| (next - x).max(0));
            (*x, (*width).min(room))
        })
        .collect()
}

/// Resizes `control` where it is, without painting.
unsafe fn size(control: HWND, width: i32, height: i32) {
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
    // SAFETY: a live control of this window.
    unsafe {
        let _ = SetWindowPos(control, None, 0, 0, width.max(0), height, flags);
    }
}

/// Gives the page at `index` and its controls their places in the window's
/// current layout, keeping how far it is scrolled. Does nothing when they
/// have them already.
pub(super) unsafe fn place_page(window: HWND, index: usize) {
    // SAFETY: the borrow copies out what the page needs. The controls are
    // measured and moved after it, since that sends messages.
    unsafe {
        let Ok(Some(_)) = super::build::ensure_page(window, index) else {
            return;
        };
        let Some(Some((page, builder, layout, fields, controls))) = with_state(window, |state| {
            let spot = PlacedFor {
                page: state.layout.page,
                column: state.layout.column,
                dpi: state.dpi,
            };
            let placed = state.placed.get_mut(index)?;
            if placed.replace(spot) == Some(spot) {
                return None;
            }
            let first: usize = state.form.pages[..index]
                .iter()
                .map(|page| page.fields.len())
                .sum();
            let range = first..first + state.form.pages.get(index)?.fields.len();
            let (fields, controls): (Vec<_>, Vec<_>) =
                state.fields.get(range)?.iter().cloned().unzip();
            let builder = Builder::of(state);
            let page = (*state.pages.get(index)?)?;
            Some((page, builder, state.layout.clone(), fields, controls))
        }) else {
            return;
        };
        let plan = builder.plan_page(page, &fields, &controls, layout.column);
        let Some(Some(scroll)) = with_state(window, |state| {
            let old = state.scrolls.get_mut(index)?;
            let mut scroll = PageScroll::new(plan.height, layout.page.height);
            scroll.apply(ScrollInput::To(old.offset()), 0);
            *old = scroll;
            *state.cards.get_mut(index)? = plan.cards;
            Some(scroll)
        }) else {
            return;
        };
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
        let area = layout.page;
        let _ = SetWindowPos(page, None, area.x, area.y, area.width, area.height, flags);
        set_bar(page, scroll);
        for (control, rect) in plan.moves {
            let y = rect.y - scroll.offset();
            let _ = SetWindowPos(control, None, rect.x, y, rect.width, rect.height, flags);
        }
        let all = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN;
        let _ = RedrawWindow(Some(page), None, None, all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_mark_is_cut_short_only_by_its_neighbor() {
        assert_eq!(
            mark_spans(vec![(0, 40), (39, 62), (180, 30)]),
            [(0, 39), (39, 62), (180, 30)]
        );
    }
}
