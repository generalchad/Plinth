//! The text formats a space draws with, one set per display scale: a space's
//! text is as large on its monitor as Explorer's, and two spaces on monitors
//! of different scale each keep their own.

use std::cell::OnceCell;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT, DWRITE_WORD_WRAPPING, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
};

use super::graphics::{character_trimming, make_format, role_format_for};
use super::*;
use crate::render::{BASE_DPI, ItemLayout};
use crate::win32::typography as win_typography;
use plinth_core::theme::TitleAlignment;
use plinth_core::typography::{Role, Typography};

/// Number of 10-percent steps in `LABEL_SIZE_RANGE` (`80..=180`).
const LABEL_STEPS: usize = ((LABEL_SIZE_RANGE.1 - LABEL_SIZE_RANGE.0) / 10 + 1) as usize;

/// The text families, found once for every set.
#[derive(Clone, Copy)]
pub(super) struct Families {
    /// The default UI text family, as a wide string.
    pub(super) text: PCWSTR,
    /// What a role that names no family is drawn with.
    pub(super) default: &'static str,
    /// The icon font, when one is installed.
    pub(super) glyph: Option<PCWSTR>,
}

/// One display scale's formats, from the type scale in force.
pub(super) struct TextFormats {
    pub(super) dwrite: IDWriteFactory,
    display: f32,
    default_family: &'static str,
    typography: Typography,
    pub(super) title_format: IDWriteTextFormat,
    /// Centered single-line title format for centered title alignment.
    pub(super) title_center_format: IDWriteTextFormat,
    /// Trailing single-line title format for right-aligned title text.
    pub(super) title_right_format: IDWriteTextFormat,
    /// Like `title_format` but without ellipsis trimming, so the caret and
    /// selection positions match the text while renaming.
    pub(super) edit_format: IDWriteTextFormat,
    /// Label formats by 10-percent step, built lazily on first use so startup
    /// creates only the configured step rather than all 11 × 3 variants.
    label_formats: [OnceCell<IDWriteTextFormat>; LABEL_STEPS],
    /// Leading-aligned wrapping label formats for icon cells that draw an
    /// inline cloud status glyph before the label.
    grid_leading_label_formats: [OnceCell<IDWriteTextFormat>; LABEL_STEPS],
    /// The same sizes for an inline cell's single left-aligned line.
    inline_label_formats: [OnceCell<IDWriteTextFormat>; LABEL_STEPS],
    /// How many lines each icon label takes in these formats, measured once.
    pub(super) label_lines: LabelLines,
    /// The Details row and header text: one left-aligned and one
    /// right-aligned line, centered vertically.
    pub(super) details_format: IDWriteTextFormat,
    pub(super) details_right_format: IDWriteTextFormat,
    pub(super) glyph_format: Option<IDWriteTextFormat>,
    /// A space's placeholder text: centered both ways, wrapping, and breaking
    /// a long path anywhere rather than running past the edge.
    pub(super) placeholder_format: IDWriteTextFormat,
}

impl TextFormats {
    pub(super) fn new(
        dwrite: &IDWriteFactory,
        families: Families,
        dpi: u32,
    ) -> Result<Self, PlatformError> {
        Self::new_with_typography(dwrite, families, dpi, None)
    }

    pub(super) fn new_with_typography(
        dwrite: &IDWriteFactory,
        families: Families,
        dpi: u32,
        custom: Option<&Typography>,
    ) -> Result<Self, PlatformError> {
        let display = dpi as f32 / BASE_DPI as f32;
        let resolved = custom.cloned().unwrap_or_else(win_typography::current);
        let role = |role, size: f32| {
            role_format_for(dwrite, &resolved, role, size * display, families.default)
        };
        // SAFETY: plain DirectWrite resource creation on a live factory.
        unsafe {
            let title_format = role(Role::SpaceTitle, 1.0)?;
            title_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            title_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            title_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            trim(dwrite, &title_format)?;

            let title_center_format = role(Role::SpaceTitle, 1.0)?;
            title_center_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            title_center_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            title_center_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            trim(dwrite, &title_center_format)?;

            let title_right_format = role(Role::SpaceTitle, 1.0)?;
            title_right_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            title_right_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            title_right_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            trim(dwrite, &title_right_format)?;

            let edit_format = role(Role::SpaceTitle, 1.0)?;
            edit_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            edit_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            edit_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;

            // A Details row and header are single, vertically centered lines;
            // values can be left or right aligned.
            let details_format = role(Role::Details, 1.0)?;
            details_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            details_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            details_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            trim(dwrite, &details_format)?;
            let details_right_format = role(Role::Details, 1.0)?;
            details_right_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            details_right_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            details_right_format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            trim(dwrite, &details_right_format)?;

            let placeholder_format = role(Role::Placeholder, 1.0)?;
            placeholder_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            placeholder_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            placeholder_format.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;

            Ok(Self {
                dwrite: dwrite.clone(),
                display,
                default_family: families.default,
                typography: resolved,
                title_format,
                title_center_format,
                title_right_format,
                edit_format,
                label_formats: std::array::from_fn(|_| OnceCell::new()),
                grid_leading_label_formats: std::array::from_fn(|_| OnceCell::new()),
                inline_label_formats: std::array::from_fn(|_| OnceCell::new()),
                label_lines: LabelLines::default(),
                details_format,
                details_right_format,
                glyph_format: glyph_format(dwrite, families, display)?,
                placeholder_format,
            })
        }
    }

    /// Title text format matching `alignment`.
    pub(super) fn title_format(&self, alignment: TitleAlignment) -> &IDWriteTextFormat {
        match alignment {
            TitleAlignment::Left => &self.title_format,
            TitleAlignment::Center => &self.title_center_format,
            TitleAlignment::Right => &self.title_right_format,
        }
    }

    /// The label format for a size percent and item layout, rounded to the
    /// nearest cached step.
    pub(super) fn item_label_format_for(&self, size: u8, layout: ItemLayout) -> &IDWriteTextFormat {
        let (index, scale) = label_step(size);
        match layout {
            ItemLayout::Grid => self.label_formats[index].get_or_init(|| {
                self.build_label_format(
                    scale,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                    DWRITE_WORD_WRAPPING_WRAP,
                )
            }),
            ItemLayout::Inline => self.inline_label_formats[index].get_or_init(|| {
                self.build_label_format(
                    scale,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                    DWRITE_WORD_WRAPPING_NO_WRAP,
                )
            }),
            ItemLayout::Details | ItemLayout::Tiles | ItemLayout::Content => &self.details_format,
        }
    }

    /// Leading-aligned wrapping label format for icon cells carrying an
    /// inline cloud status glyph before line 1.
    pub(super) fn grid_leading_label_format_for(&self, size: u8) -> &IDWriteTextFormat {
        let (index, scale) = label_step(size);
        self.grid_leading_label_formats[index].get_or_init(|| {
            self.build_label_format(
                scale,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                DWRITE_WORD_WRAPPING_WRAP,
            )
        })
    }

    fn build_label_format(
        &self,
        scale: f32,
        alignment: DWRITE_TEXT_ALIGNMENT,
        wrapping: DWRITE_WORD_WRAPPING,
    ) -> IDWriteTextFormat {
        let make = || -> Result<IDWriteTextFormat, PlatformError> {
            let format = role_format_for(
                &self.dwrite,
                &self.typography,
                Role::ItemLabel,
                scale * self.display,
                self.default_family,
            )?;
            // SAFETY: plain DirectWrite resource configuration on a live format.
            unsafe {
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                format.SetTextAlignment(alignment)?;
                format.SetWordWrapping(wrapping)?;
                trim(&self.dwrite, &format)?;
            }
            Ok(format)
        };
        make().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not create item label text format; using details format");
            self.details_format.clone()
        })
    }
}

fn label_step(size: u8) -> (usize, f32) {
    let clamped = size.clamp(LABEL_SIZE_RANGE.0, LABEL_SIZE_RANGE.1);
    let index = usize::from((clamped - LABEL_SIZE_RANGE.0 + 5) / 10);
    let percent = LABEL_SIZE_RANGE.0 + (index as u8) * 10;
    (index, f32::from(percent) / 100.0)
}

/// A glyph centered both ways, at `display` times its 96-DPI size.
pub(super) fn glyph_format(
    dwrite: &IDWriteFactory,
    families: Families,
    display: f32,
) -> Result<Option<IDWriteTextFormat>, PlatformError> {
    let Some(family) = families.glyph else {
        return Ok(None);
    };
    // SAFETY: plain DirectWrite resource creation on a live factory.
    unsafe {
        let format = make_format(dwrite, family, DWRITE_FONT_WEIGHT_NORMAL, 12.0 * display)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        Ok(Some(format))
    }
}

/// Ends a line that does not fit in `format` with an ellipsis.
unsafe fn trim(dwrite: &IDWriteFactory, format: &IDWriteTextFormat) -> Result<(), PlatformError> {
    // SAFETY: live DirectWrite objects of this thread.
    unsafe {
        let sign = dwrite.CreateEllipsisTrimmingSign(format)?;
        format.SetTrimming(&character_trimming(), &sign)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    use super::*;

    #[test]
    fn a_space_s_text_grows_with_the_display() {
        // SAFETY: initialises COM on the test thread; a repeat call is
        // harmless.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let graphics = graphics().expect("graphics");
        let label = |dpi, layout| {
            let formats = graphics.text_at(dpi);
            // SAFETY: a live format of this thread.
            unsafe { formats.item_label_format_for(100, layout).GetFontSize() }
        };
        for layout in [ItemLayout::Grid, ItemLayout::Inline, ItemLayout::Details] {
            assert_eq!(label(96, layout), 12.0, "{layout:?}");
            // Windows' own icon label at 125 % and 150 %.
            assert_eq!(label(120, layout), 15.0, "{layout:?}");
            assert_eq!(label(144, layout), 18.0, "{layout:?}");
        }
        assert!(
            Rc::ptr_eq(&graphics.text_at(120), &graphics.text_at(120)),
            "a set is made once"
        );
    }

    #[test]
    fn grid_labels_follow_the_item_label_role() {
        use plinth_core::typography::{Font, Typography};

        // SAFETY: initialises COM on the test thread; a repeat call is
        // harmless.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut custom = Typography::new();
        custom.set(Role::ItemLabel, Font::new("", 18.0, 700));
        crate::win32::typography::set(custom);
        crate::render::d2d::rebuild_text_formats();

        let graphics = graphics().expect("graphics");
        let formats = graphics.text_at(96);
        let grid = formats.item_label_format_for(100, ItemLayout::Grid);
        let inline = formats.item_label_format_for(100, ItemLayout::Inline);
        // SAFETY: live formats of this thread.
        unsafe {
            assert_eq!(grid.GetFontSize(), 18.0);
            assert_eq!(grid.GetFontSize(), inline.GetFontSize());
            assert_eq!(grid.GetFontWeight().0, 700);
            assert_eq!(grid.GetFontWeight(), inline.GetFontWeight());
        }

        crate::win32::typography::set(Typography::default());
        crate::render::d2d::rebuild_text_formats();
    }
}
