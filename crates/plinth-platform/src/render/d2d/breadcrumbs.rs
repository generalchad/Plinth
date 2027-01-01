//! Per-segment geometry for clickable lens breadcrumb titles (ROADMAP F-75,
//! D43). Shares DirectWrite cluster metrics with `title_cut.rs` so hit rects
//! and hover underlines stay aligned at every display scale.

use plinth_core::geometry::Rect;
use plinth_core::theme::TitleAlignment;
use plinth_core::typography::Typography;
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_RANGE, IDWriteFactory, IDWriteTextFormat};

use super::title_cut::{Cluster, ELLIPSIS, clusters, keep_end_start};
use super::{Painter, graphics, text_formats};

/// One clickable ancestor segment of a browsed lens breadcrumb title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreadcrumbSegment {
    /// 0 for the lens root folder, 1 for the first subfolder, and so on.
    pub depth: usize,
    /// Segment hit rectangle in window-local pixels (relative to the space origin).
    pub rect: Rect,
    /// UTF-16 start offset inside the displayed (possibly ellipsis-prefixed) title.
    pub utf16_start: u32,
    /// UTF-16 length inside the displayed title.
    pub utf16_len: u32,
}

/// Cumulative x-offset (in DIPs) at UTF-16 index `offset` in `clusters`.
fn width_at(clusters: &[Cluster], offset: usize) -> f32 {
    let mut pos = 0usize;
    let mut x = 0.0f32;
    for cluster in clusters {
        if pos >= offset {
            break;
        }
        if pos + cluster.length <= offset {
            x += cluster.width;
            pos += cluster.length;
        } else {
            break;
        }
    }
    x
}

/// Maps a browsed lens title's clickable ancestor segments onto `text_rect`
/// using the exact cluster widths that `title_cut.rs` cuts from. Pure, so
/// truncation, separator skipping, and alignment are tested without DirectWrite.
pub(super) fn breadcrumb_segments(
    full_title: &str,
    sep: &str,
    clusters: &[Cluster],
    ellipsis_width: f32,
    room: f32,
    text_rect: Rect,
    alignment: TitleAlignment,
) -> Vec<BreadcrumbSegment> {
    if sep.is_empty() || room <= 0.0 || text_rect.height <= 0 {
        return Vec::new();
    }
    let parts: Vec<&str> = full_title.split(sep).collect();
    if parts.len() < 2 {
        return Vec::new();
    }

    let total_utf16: usize = clusters.iter().map(|c| c.length).sum();
    let cut = keep_end_start(clusters, ellipsis_width, room);
    let total_width: f32 = clusters.iter().map(|c| c.width).sum();
    let drawn_width = if cut == 0 {
        total_width
    } else {
        ellipsis_width + (total_width - width_at(clusters, cut))
    };
    let base_x = if drawn_width < room {
        match alignment {
            TitleAlignment::Left => text_rect.x as f32,
            TitleAlignment::Center => text_rect.x as f32 + (room - drawn_width) * 0.5,
            TitleAlignment::Right => text_rect.x as f32 + (room - drawn_width),
        }
    } else {
        text_rect.x as f32
    };
    let clip_left = text_rect.x;
    let clip_right = text_rect.right();

    let push_rect = |out: &mut Vec<BreadcrumbSegment>,
                     depth: usize,
                     x0: f32,
                     x1: f32,
                     utf16_start: usize,
                     utf16_len: usize| {
        if utf16_len == 0 {
            return;
        }
        let left = (x0.floor() as i32).max(clip_left);
        let right = (x1.ceil() as i32).min(clip_right);
        if right <= left {
            return;
        }
        out.push(BreadcrumbSegment {
            depth,
            rect: Rect::new(left, text_rect.y, right - left, text_rect.height),
            utf16_start: utf16_start as u32,
            utf16_len: utf16_len as u32,
        });
    };

    let mut out = Vec::new();
    if cut > 0 {
        // The leading ellipsis stands in for the hidden start of the path,
        // which always navigates back to the lens root (depth 0).
        push_rect(&mut out, 0, base_x, base_x + ellipsis_width, 0, 1);
    }

    let sep_utf16 = sep.encode_utf16().count();
    let cut_x = if cut > 0 {
        width_at(clusters, cut)
    } else {
        0.0
    };
    let mut cursor = 0usize;
    for (depth, part) in parts.iter().take(parts.len() - 1).enumerate() {
        let len = part.encode_utf16().count();
        let start = cursor;
        let end = (start + len).min(total_utf16);
        cursor += len + sep_utf16;
        if end <= cut {
            continue;
        }
        let vis_start = start.max(cut);
        if cut == 0 {
            let x0 = base_x + width_at(clusters, vis_start);
            let x1 = base_x + width_at(clusters, end);
            push_rect(&mut out, depth, x0, x1, vis_start, end - vis_start);
        } else {
            let x0 = base_x + ellipsis_width + (width_at(clusters, vis_start) - cut_x);
            let x1 = base_x + ellipsis_width + (width_at(clusters, end) - cut_x);
            let disp_start = 1 + (vis_start - cut);
            push_rect(&mut out, depth, x0, x1, disp_start, end - vis_start);
        }
    }
    out
}

/// Measures clickable breadcrumb segments for `title` using the exact font,
/// size, alignment, and DPI used by `title.rs`.
pub fn measure_breadcrumb_segments(
    title: &str,
    sep: &str,
    text_rect: Rect,
    dpi: u32,
    alignment: TitleAlignment,
    typography: Option<&Typography>,
) -> Vec<BreadcrumbSegment> {
    if title.is_empty() || sep.is_empty() || text_rect.width <= 0 || text_rect.height <= 0 {
        return Vec::new();
    }
    let Ok(g) = graphics() else {
        return Vec::new();
    };
    let owned_formats;
    let formats = if let Some(custom) = typography {
        match text_formats::TextFormats::new_with_typography(
            &g.dwrite,
            g.families,
            dpi,
            Some(custom),
        ) {
            Ok(f) => {
                owned_formats = f;
                &owned_formats
            }
            Err(_) => return Vec::new(),
        }
    } else {
        // Keep the Rc alive for this call.
        let cached = g.text_at(dpi);
        let format = cached.title_format(alignment);
        let utf16: Vec<u16> = title.encode_utf16().collect();
        let height = text_rect.height as f32;
        let Some(measured) = clusters(&g.dwrite, format, &utf16, height) else {
            return Vec::new();
        };
        let ellipsis_w = clusters(&g.dwrite, format, ELLIPSIS, height)
            .map(|c| c.iter().map(|m| m.width).sum())
            .unwrap_or(0.0);
        return breadcrumb_segments(
            title,
            sep,
            &measured,
            ellipsis_w,
            text_rect.width as f32,
            text_rect,
            alignment,
        );
    };
    let format = formats.title_format(alignment);
    let utf16: Vec<u16> = title.encode_utf16().collect();
    let height = text_rect.height as f32;
    let Some(measured) = clusters(&g.dwrite, format, &utf16, height) else {
        return Vec::new();
    };
    let ellipsis_w = clusters(&g.dwrite, format, ELLIPSIS, height)
        .map(|c| c.iter().map(|m| m.width).sum())
        .unwrap_or(0.0);
    breadcrumb_segments(
        title,
        sep,
        &measured,
        ellipsis_w,
        text_rect.width as f32,
        text_rect,
        alignment,
    )
}

impl Painter {
    /// Returns displayed UTF-16 `(start, len)` ranges to underline for the
    /// hovered breadcrumb `depth`, reusing the cached `title_cut` clusters.
    pub(super) fn hovered_breadcrumb_ranges(
        &self,
        sep: &str,
        room: f32,
        text_rect: Rect,
        alignment: TitleAlignment,
        depth: usize,
    ) -> Vec<(u32, u32)> {
        let Some(cut) = self.title_cut.as_ref() else {
            return Vec::new();
        };
        let Ok(full) = String::from_utf16(&cut.full) else {
            return Vec::new();
        };
        breadcrumb_segments(
            &full,
            sep,
            &cut.clusters,
            cut.ellipsis,
            room,
            text_rect,
            alignment,
        )
        .into_iter()
        .filter(|seg| seg.depth == depth)
        .map(|seg| (seg.utf16_start, seg.utf16_len))
        .collect()
    }
}

/// Builds a single-line DirectWrite layout for `title` with `ranges` underlined.
///
/// # Safety
/// Caller must pass live DirectWrite objects and a valid `DWRITE_TEXT_RANGE`
/// within `title`.
pub(super) unsafe fn underlined_title_layout(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    title: &[u16],
    width: f32,
    height: f32,
    ranges: &[(u32, u32)],
) -> Option<windows::Win32::Graphics::DirectWrite::IDWriteTextLayout> {
    // SAFETY: live DirectWrite objects and valid UTF-16 slice.
    let layout =
        unsafe { dwrite.CreateTextLayout(title, format, width.max(0.0), height.max(0.0)) }.ok()?;
    for &(start, len) in ranges {
        if (start as usize) + (len as usize) <= title.len() && len > 0 {
            let range = DWRITE_TEXT_RANGE {
                startPosition: start,
                length: len,
            };
            // SAFETY: `range` is bounds-checked against `title.len()`.
            unsafe {
                let _ = layout.SetUnderline(true, range);
            }
        }
    }
    Some(layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_clusters(text: &str) -> Vec<Cluster> {
        text.chars()
            .map(|ch| Cluster {
                length: ch.len_utf16(),
                width: 10.0,
            })
            .collect()
    }

    #[test]
    fn maps_ancestors_only_and_skips_separators() {
        let title = "Docs \u{203A} 2026 \u{203A} Invoices";
        let clusters = unit_clusters(title);
        let rect = Rect::new(20, 0, 400, 28);
        let segs = breadcrumb_segments(
            title,
            " \u{203A} ",
            &clusters,
            10.0,
            400.0,
            rect,
            TitleAlignment::Left,
        );
        assert_eq!(segs.len(), 2);
        // "Docs" -> 0..4, width 40
        assert_eq!(segs[0].depth, 0);
        assert_eq!(segs[0].rect, Rect::new(20, 0, 40, 28));
        assert_eq!((segs[0].utf16_start, segs[0].utf16_len), (0, 4));
        // " › " -> 30 px skipped, "2026" -> 7..11, x = 90..130
        assert_eq!(segs[1].depth, 1);
        assert_eq!(segs[1].rect, Rect::new(90, 0, 40, 28));
        assert_eq!((segs[1].utf16_start, segs[1].utf16_len), (7, 4));
    }

    #[test]
    fn truncated_title_maps_leading_ellipsis_to_root() {
        let title = "Downloads \u{203A} 2026 \u{203A} Invoices";
        let clusters = unit_clusters(title);
        let rect = Rect::new(10, 0, 150, 28);
        // Room = 150 px fits ellipsis (10) + 14 chars = "…2026 › Invoices" (cut inside "Downloads › 2026").
        let segs = breadcrumb_segments(
            title,
            " \u{203A} ",
            &clusters,
            10.0,
            150.0,
            rect,
            TitleAlignment::Left,
        );
        assert!(!segs.is_empty());
        assert_eq!(segs[0].depth, 0);
        assert_eq!((segs[0].utf16_start, segs[0].utf16_len), (0, 1));
        assert_eq!(segs[0].rect, Rect::new(10, 0, 10, 28));
        assert!(segs.iter().any(|s| s.depth == 1));
        assert!(segs.iter().all(|s| s.depth < 2));
    }

    #[test]
    fn heavy_truncation_keeps_only_ellipsis_mapped_to_root() {
        let title = "Downloads \u{203A} 2026 \u{203A} Invoices";
        let clusters = unit_clusters(title);
        let rect = Rect::new(10, 0, 50, 28);
        let segs = breadcrumb_segments(
            title,
            " \u{203A} ",
            &clusters,
            10.0,
            50.0,
            rect,
            TitleAlignment::Left,
        );
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].depth, 0);
        assert_eq!((segs[0].utf16_start, segs[0].utf16_len), (0, 1));
    }

    #[test]
    fn centered_title_shifts_segments_by_half_the_spare_room() {
        let title = "A \u{203A} B";
        let clusters = unit_clusters(title); // 50 px wide
        let rect = Rect::new(0, 0, 150, 28); // spare 100 px -> offset 50
        let segs = breadcrumb_segments(
            title,
            " \u{203A} ",
            &clusters,
            10.0,
            150.0,
            rect,
            TitleAlignment::Center,
        );
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].rect, Rect::new(50, 0, 10, 28));
    }

    #[test]
    fn right_aligned_title_shifts_segments_by_full_spare_room() {
        let title = "A \u{203A} B";
        let clusters = unit_clusters(title); // 50 px wide
        let rect = Rect::new(10, 0, 150, 28); // spare 100 px -> offset 10 + 100 = 110
        let segs = breadcrumb_segments(
            title,
            " \u{203A} ",
            &clusters,
            10.0,
            150.0,
            rect,
            TitleAlignment::Right,
        );
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].rect, Rect::new(110, 0, 10, 28));
    }
}
