//! Where the parts of the settings window go for a client size and DPI, and
//! the size it opens at (ROADMAP D26). Pure: the window turns the rects into
//! `SetWindowPos` calls and paints the dividers.

use plinth_core::geometry::{Rect, Size};

/// The window's layout units, at 96 DPI.
const MARGIN: i32 = 12;
const SCOPE_WIDTH: i32 = 176;
const NAV_WIDTH: i32 = 168;
/// Between two panes; the divider runs down its middle.
const PANE_GAP: i32 = 12;
const SEARCH_HEIGHT: i32 = 24;
const SEARCH_GAP: i32 = 8;
const TITLE_HEIGHT: i32 = 36;
const BANNER_HEIGHT: i32 = 36;
const COMMAND_BAR_HEIGHT: i32 = 58;
const BUTTON: (i32, i32) = (96, 30);
const BUTTON_GAP: i32 = 8;
/// From here on the scopes and the categories stand side by side; a narrower
/// window stacks them.
const WIDE_FROM: i32 = 900;
/// Lines longer than this are hard to read, so a wider page centers them.
const MAX_COLUMN: i32 = 760;
/// The smallest client area. It fits a 640 × 360 screen.
const MIN_CLIENT: (i32, i32) = (600, 310);
/// The width the window opens at, and the range its height may take from its
/// share of the screen.
const OPEN_WIDTH: i32 = 1000;
const OPEN_HEIGHT: (i32, i32) = (600, 900);
/// Kept clear around a window as large as its screen.
const SCREEN_MARGIN: i32 = 8;

fn scaled(value: i32, dpi: u32) -> i32 {
    (i64::from(value) * i64::from(dpi) / 96) as i32
}

/// What the layout depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Contents {
    pub(crate) client: Size,
    pub(crate) dpi: u32,
    /// The height of the scopes pane's rows, 0 without one.
    pub(crate) scope_rows: i32,
    pub(crate) has_search: bool,
    /// The width of a page's scroll bar.
    pub(crate) scroll_bar: i32,
    /// The height of the banner's wrapped text.
    pub(crate) banner_text: i32,
}

/// The settings window's parts, in client pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SettingsLayout {
    pub(crate) search: Option<Rect>,
    /// The search results, in place of both lists.
    pub(crate) results: Rect,
    pub(crate) scopes: Option<Rect>,
    pub(crate) categories: Rect,
    /// Lines between the panes.
    pub(crate) dividers: Vec<Rect>,
    /// The title's line and the banner under it, as wide as the page's cards.
    pub(crate) title: Rect,
    pub(crate) banner: Rect,
    /// The page's container, whose scroll bar is at the window's edge.
    pub(crate) page: Rect,
    /// The page's column of fields: its left edge in the page, and its width.
    /// The scroll bar's room is left out whether or not it shows, so pages do
    /// not shift against each other.
    pub(crate) column: (i32, i32),
    pub(crate) command_bar_top: i32,
    /// OK, Cancel, and Apply.
    pub(crate) buttons: [Rect; 3],
}

impl SettingsLayout {
    /// `edge` is the room the page keeps beside its cards.
    pub(crate) fn new(contents: Contents, edge: i32) -> Self {
        let s = |value| scaled(value, contents.dpi);
        let Size { width, height } = contents.client;
        let margin = s(MARGIN);
        let command_bar_top = (height - s(COMMAND_BAR_HEIGHT)).max(0);
        let gap = s(PANE_GAP);
        let has_scopes = contents.scope_rows > 0;
        let is_wide = has_scopes && width >= s(WIDE_FROM);

        let nav_width = if is_wide {
            s(SCOPE_WIDTH) + gap + s(NAV_WIDTH)
        } else {
            s(SCOPE_WIDTH)
        };
        let search = contents
            .has_search
            .then(|| Rect::new(margin, margin, nav_width, s(SEARCH_HEIGHT)));
        let top = search.map_or(margin, |search| search.y + search.height + s(SEARCH_GAP));
        let nav_height = (command_bar_top - margin - top).max(0);
        let results = Rect::new(margin, top, nav_width, nav_height);

        let mut dividers = Vec::new();
        let (scopes, categories) = if is_wide {
            let x = margin + s(SCOPE_WIDTH);
            dividers.push(Rect::new(x + gap / 2, top, 1, nav_height));
            (
                Some(Rect::new(margin, top, s(SCOPE_WIDTH), nav_height)),
                Rect::new(x + gap, top, s(NAV_WIDTH), nav_height),
            )
        } else if has_scopes {
            // The categories are used more, so the scopes scroll first.
            let scopes = contents.scope_rows.min(nav_height * 2 / 5);
            let used = (scopes + gap).min(nav_height);
            dividers.push(Rect::new(margin, top + scopes + gap / 2, nav_width, 1));
            (
                Some(Rect::new(margin, top, nav_width, scopes)),
                Rect::new(margin, top + used, nav_width, nav_height - used),
            )
        } else {
            (None, results)
        };

        let page_x = margin + nav_width + gap;
        dividers.push(Rect::new(
            page_x - gap / 2,
            margin,
            1,
            (command_bar_top - 2 * margin).max(0),
        ));
        let page_width = (width - page_x).max(0);
        let room = (page_width - contents.scroll_bar).max(0);
        let column = room.min(s(MAX_COLUMN));
        let column_x = (room - column) / 2;

        let cards = (column - 2 * edge).max(0);
        let title = Rect::new(page_x + column_x + edge, margin, cards, s(TITLE_HEIGHT));
        let banner = Rect::new(
            title.x,
            title.y + title.height,
            cards,
            contents.banner_text.max(s(BANNER_HEIGHT)),
        );
        let page_top = banner.y + banner.height;
        let page = Rect::new(
            page_x,
            page_top,
            page_width,
            (command_bar_top - page_top).max(0),
        );

        let (button_width, button_height) = (s(BUTTON.0), s(BUTTON.1));
        let button = |from_right: i32| {
            Rect::new(
                width - margin - button_width - from_right * (button_width + s(BUTTON_GAP)),
                command_bar_top + (s(COMMAND_BAR_HEIGHT) - button_height) / 2,
                button_width,
                button_height,
            )
        };
        Self {
            search,
            results,
            scopes,
            categories,
            dividers,
            title,
            banner,
            page,
            column: (column_x, column),
            command_bar_top,
            buttons: [button(2), button(1), button(0)],
        }
    }
}

/// The largest client area a window with a border of `frame` pixels in all
/// has on a screen with the work area `work`.
fn largest_client(work: Size, frame: Size, dpi: u32) -> Size {
    let margins = 2 * scaled(SCREEN_MARGIN, dpi);
    Size::new(
        (work.width - frame.width - margins).max(1),
        (work.height - frame.height - margins).max(1),
    )
}

/// The client area to open at: `chosen` (at 96 DPI) when the user resized the
/// window before, else a width that shows both lists and three quarters of the
/// screen's height, within limits. Never larger than the screen.
pub(crate) fn opening_client(work: Size, frame: Size, dpi: u32, chosen: Option<Size>) -> Size {
    let wanted = match chosen {
        Some(size) => Size::new(scaled(size.width, dpi), scaled(size.height, dpi)),
        None => {
            let (least, most) = OPEN_HEIGHT;
            let share = work.height * 3 / 4;
            Size::new(
                scaled(OPEN_WIDTH, dpi),
                share.clamp(scaled(least, dpi), scaled(most, dpi)),
            )
        }
    };
    let least = smallest_client(work, frame, dpi);
    let most = largest_client(work, frame, dpi);
    Size::new(
        wanted.width.clamp(least.width, most.width),
        wanted.height.clamp(least.height, most.height),
    )
}

/// The smallest client area the user can resize to, which is smaller still on
/// a screen it would not fit.
pub(crate) fn smallest_client(work: Size, frame: Size, dpi: u32) -> Size {
    let most = largest_client(work, frame, dpi);
    Size::new(
        scaled(MIN_CLIENT.0, dpi).min(most.width),
        scaled(MIN_CLIENT.1, dpi).min(most.height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: i32 = 16;

    fn contents(width: i32, height: i32, dpi: u32) -> Contents {
        Contents {
            client: Size::new(width, height),
            dpi,
            scope_rows: scaled(30 * 8, dpi),
            has_search: true,
            scroll_bar: scaled(17, dpi),
            banner_text: 0,
        }
    }

    fn frame(dpi: u32) -> Size {
        Size::new(scaled(16, dpi), scaled(39, dpi))
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    /// Screens from the smallest supported to 4K, by logical size and DPI.
    const SCREENS: [(i32, i32, u32); 8] = [
        (640, 360, 96),
        (1366, 728, 96),
        (1366, 720, 144),
        (1280, 760, 144),
        (1920, 1032, 96),
        (1920, 1008, 192),
        (2560, 1392, 96),
        (3840, 2088, 144),
    ];

    #[test]
    fn every_part_is_inside_the_window_and_none_overlap() {
        for (width, height, dpi) in SCREENS {
            let work = Size::new(width, height);
            let opened = opening_client(work, frame(dpi), dpi, None);
            let least = smallest_client(work, frame(dpi), dpi);
            for client in [opened, least, work] {
                let layout = SettingsLayout::new(contents(client.width, client.height, dpi), EDGE);
                let mut parts = vec![layout.categories, layout.title, layout.banner, layout.page];
                parts.extend(layout.search);
                parts.extend(layout.scopes);
                parts.extend(layout.buttons);
                for (index, part) in parts.iter().enumerate() {
                    let context = format!("{client:?} at {dpi}: part {index} {part:?}");
                    assert!(part.x >= 0 && part.y >= 0, "{context}");
                    assert!(part.width > 0 && part.height > 0, "{context}");
                    assert!(part.x + part.width <= client.width, "{context}");
                    assert!(part.y + part.height <= client.height, "{context}");
                    for other in &parts[index + 1..] {
                        assert!(!overlap(*part, *other), "{context} meets {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_window_opens_inside_every_screen() {
        for (width, height, dpi) in SCREENS {
            let work = Size::new(width, height);
            for chosen in [None, Some(Size::new(5000, 5000)), Some(Size::new(1, 1))] {
                let client = opening_client(work, frame(dpi), dpi, chosen);
                assert!(client.width + frame(dpi).width < width, "{work:?}");
                assert!(client.height + frame(dpi).height < height, "{work:?}");
            }
        }
    }

    #[test]
    fn the_height_follows_the_screen_within_limits() {
        let height = |work: i32| opening_client(Size::new(2560, work), frame(96), 96, None).height;
        assert_eq!(height(1032), 774);
        assert_eq!(height(1392), 900, "no taller on a large screen");
        assert_eq!(height(728), 600, "no shorter while the screen has room");
        assert_eq!(height(600), 545, "then what the screen leaves");
    }

    #[test]
    fn a_size_the_user_chose_is_kept_at_another_scale() {
        let work = Size::new(3840, 2088);
        let chosen = Some(Size::new(1200, 700));
        let client = opening_client(work, frame(144), 144, chosen);
        assert_eq!(client, Size::new(1800, 1050));
    }

    #[test]
    fn a_narrow_window_stacks_the_lists_and_a_wide_one_centers_the_page() {
        let wide = SettingsLayout::new(contents(1000, 700, 96), EDGE);
        let scopes = wide.scopes.unwrap();
        assert!(scopes.x + scopes.width < wide.categories.x);
        assert_eq!(scopes.y, wide.categories.y);

        let narrow = SettingsLayout::new(contents(800, 700, 96), EDGE);
        let scopes = narrow.scopes.unwrap();
        assert_eq!(scopes.x, narrow.categories.x);
        assert!(scopes.y + scopes.height < narrow.categories.y);
        assert!(scopes.height < narrow.categories.height);

        let huge = SettingsLayout::new(contents(2500, 1300, 96), EDGE);
        let (x, width) = huge.column;
        assert_eq!(width, MAX_COLUMN);
        assert_eq!(x, (huge.page.width - 17 - width) / 2);
        assert_eq!(huge.title.x, huge.page.x + x + EDGE);
        assert_eq!(huge.title.width, width - 2 * EDGE);
    }

    #[test]
    fn a_banner_of_several_lines_moves_the_page_down() {
        let plain = SettingsLayout::new(contents(1000, 700, 96), EDGE);
        let wrapped = Contents {
            banner_text: 60,
            ..contents(1000, 700, 96)
        };
        let wrapped = SettingsLayout::new(wrapped, EDGE);
        assert_eq!(wrapped.page.y - plain.page.y, 60 - BANNER_HEIGHT);
        assert_eq!(wrapped.command_bar_top, plain.command_bar_top);
    }
}
