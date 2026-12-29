//! A long title cut from its start to fit its room, as a lens browsed into a
//! subfolder shows `… › Sub`. The cut is measured once per title and redone
//! by arithmetic as the width changes.

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_CLUSTER_METRICS, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};

use super::Painter;

/// The ellipsis a title cut from its start begins with.
pub(super) const ELLIPSIS: &[u16] = &[0x2026];

/// One DirectWrite cluster of a title: the UTF-16 units it spans and its
/// width. A cluster is what a cut may not split: a surrogate pair, a letter
/// with its accents, an emoji sequence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cluster {
    pub(super) length: usize,
    pub(super) width: f32,
}

/// A title measured once, and its last cut. A width change recuts it from
/// the kept clusters without DirectWrite; only a new title measures again.
pub(super) struct TitleCut {
    pub(super) full: Vec<u16>,
    /// The font size it was measured at, which follows the display.
    size: f32,
    pub(super) clusters: Vec<Cluster>,
    pub(super) ellipsis: f32,
    pub(super) width: f32,
    text: Vec<u16>,
}

/// Where the kept end of a title of `clusters` starts, in UTF-16 units, so
/// it fits `room` after an ellipsis `ellipsis` wide: 0 when the whole title
/// fits, and the title's length (the ellipsis alone) when no cluster does.
/// Pure, so the cut is tested without DirectWrite.
pub(super) fn keep_end_start(clusters: &[Cluster], ellipsis: f32, room: f32) -> usize {
    if clusters.iter().map(|cluster| cluster.width).sum::<f32>() <= room {
        return 0;
    }
    let mut start: usize = clusters.iter().map(|cluster| cluster.length).sum();
    let mut kept = ellipsis;
    for cluster in clusters.iter().rev() {
        if kept + cluster.width > room {
            break;
        }
        kept += cluster.width;
        start -= cluster.length;
    }
    start
}

/// `title` from `start` on, after an ellipsis; the whole title at 0.
fn cut_title(title: &[u16], start: usize) -> Vec<u16> {
    if start == 0 {
        return title.to_vec();
    }
    [ELLIPSIS, &title[start..]].concat()
}

/// `text` laid out on one line in `format`, wide enough never to trim.
fn one_line(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    text: &[u16],
    height: f32,
) -> Option<IDWriteTextLayout> {
    // SAFETY: `text` and `format` are live for the call.
    unsafe { dwrite.CreateTextLayout(text, format, f32::MAX, height) }.ok()
}

/// The clusters of `text` in `format`, or `None` when DirectWrite cannot lay
/// it out.
pub(super) fn clusters(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    text: &[u16],
    height: f32,
) -> Option<Vec<Cluster>> {
    let layout = one_line(dwrite, format, text, height)?;
    let mut count = 0u32;
    // SAFETY: a null array asks only for the count; the call then fails with
    // "not sufficient buffer", which is expected.
    unsafe {
        let _ = layout.GetClusterMetrics(None, &mut count);
    }
    let mut metrics = vec![DWRITE_CLUSTER_METRICS::default(); count as usize];
    // SAFETY: the slice is sized to the count just reported.
    unsafe { layout.GetClusterMetrics(Some(&mut metrics), &mut count) }.ok()?;
    Some(
        metrics
            .iter()
            .map(|cluster| Cluster {
                length: usize::from(cluster.length),
                width: cluster.width,
            })
            .collect(),
    )
}

impl Painter {
    /// `title` cut from its start to fit `width`. A title is measured once,
    /// in its own `format` (laid out wide, so its trimming never applies),
    /// and recut by arithmetic as the width changes, so a resize lays
    /// nothing out. A title DirectWrite cannot measure is drawn whole, and
    /// the format trims it at the end as before.
    pub(super) fn title_keeping_end<'a>(
        &'a mut self,
        dwrite: &IDWriteFactory,
        format: &IDWriteTextFormat,
        title: &'a [u16],
        width: f32,
        height: f32,
    ) -> &'a [u16] {
        // SAFETY: a live format of this thread.
        let size = unsafe { format.GetFontSize() };
        if self
            .title_cut
            .as_ref()
            .is_none_or(|cut| cut.full != title || cut.size != size)
        {
            let measured = clusters(dwrite, format, title, height).zip(
                clusters(dwrite, format, ELLIPSIS, height)
                    .map(|marks| marks.iter().map(|mark| mark.width).sum()),
            );
            let (clusters, ellipsis) = measured.unwrap_or_default();
            self.title_cut = Some(TitleCut {
                full: title.to_vec(),
                size,
                clusters,
                ellipsis,
                width: f32::NAN,
                text: Vec::new(),
            });
        }
        let Some(cut) = self.title_cut.as_mut() else {
            return title;
        };
        if cut.width != width {
            cut.width = width;
            cut.text = cut_title(title, keep_end_start(&cut.clusters, cut.ellipsis, width));
        }
        &cut.text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cuts `text` to `room` units with a measure of one unit per character
    /// and per ellipsis, each `char` being one cluster.
    fn cut_to(text: &str, room: f32) -> String {
        let title: Vec<u16> = text.encode_utf16().collect();
        let clusters: Vec<Cluster> = text
            .chars()
            .map(|ch| Cluster {
                length: ch.len_utf16(),
                width: 1.0,
            })
            .collect();
        String::from_utf16(&cut_title(&title, keep_end_start(&clusters, 1.0, room))).unwrap()
    }

    #[test]
    fn a_title_that_fits_is_kept_whole() {
        assert_eq!(cut_to("Downloads", 9.0), "Downloads");
        assert_eq!(cut_to("", 0.0), "", "an empty title");
    }

    #[test]
    fn a_long_title_keeps_its_end() {
        assert_eq!(cut_to("Downloads › 2026 › Invoices", 12.0), "… › Invoices");
        assert_eq!(cut_to("Downloads › Invoices", 1.0), "…");
        assert_eq!(
            cut_to("Downloads", 0.0),
            "…",
            "nothing fits but the ellipsis"
        );
    }

    #[test]
    fn a_cut_never_splits_a_cluster() {
        // "𝄞" is a surrogate pair, and "é" written as "e" and a combining
        // accent is one cluster of two units: a cut keeps either whole.
        assert_eq!(cut_to("ab𝄞cd", 4.0), "…𝄞cd");
        assert_eq!(cut_to("ab𝄞cd", 3.0), "…cd");
        let accented = [
            Cluster {
                length: 1,
                width: 1.0,
            },
            Cluster {
                length: 2,
                width: 1.0,
            },
            Cluster {
                length: 1,
                width: 1.0,
            },
        ];
        let title: Vec<u16> = "ae\u{301}x".encode_utf16().collect();
        // A half-wide ellipsis leaves room for "é" and "x" but not "a".
        assert_eq!(
            cut_title(&title, keep_end_start(&accented, 0.5, 2.6)),
            "…e\u{301}x".encode_utf16().collect::<Vec<_>>()
        );
    }
}
