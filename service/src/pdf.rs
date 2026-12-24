//! A small A4 layout with embedded fonts (Noto, SIL Open Font License): Latin with all accents, Greek,
//! Cyrillic, Arabic, Hebrew, Devanagari and simplified Chinese. Right-to-left text is put in reading order
//! (Unicode bidirectional algorithm) and shaped. A character none of the fonts has is written as `?`, and
//! the page says so.

use std::{ops::Range, sync::OnceLock};

use anyhow::{anyhow, Context, Result};
use krilla::{
    geom::Point,
    page::PageSettings,
    text::{Font, GlyphId, KrillaGlyph},
    Document,
};
use rustybuzz::{Direction, Face, UnicodeBuffer};
use unicode_bidi::BidiInfo;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Text,
    Bold,
}

const FILES: [&[u8]; 8] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSansArabic-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansArabic-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSansHebrew-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansHebrew-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansSC-Regular.otf"),
];

struct Loaded {
    face: Face<'static>,
    font: Font,
}

fn fonts() -> Result<&'static [Loaded]> {
    static FONTS: OnceLock<Option<Vec<Loaded>>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            FILES
                .iter()
                .map(|&data| {
                    Some(Loaded { face: Face::from_slice(data, 0)?, font: Font::new(data.into(), 0)? })
                })
                .collect()
        })
        .as_deref()
        .context("an embedded font cannot be read")
}

/// The fonts to try for a character, in order.
fn chain(style: Style) -> [usize; 5] {
    let b = usize::from(style == Style::Bold);
    [b, 2 + b, 4 + b, 6, 7]
}

struct Piece {
    font: usize,
    text: String,
    glyphs: Vec<KrillaGlyph>,
    /// In units of the font size.
    width: f32,
}

fn shape(fonts: &[Loaded], font: usize, text: String, rtl: bool) -> Piece {
    let face = &fonts[font].face;
    let upem = face.units_per_em() as f32;
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(&text);
    buffer.set_direction(if rtl { Direction::RightToLeft } else { Direction::LeftToRight });
    buffer.guess_segment_properties();
    let shaped = rustybuzz::shape(face, &[], buffer);
    let infos = shaped.glyph_infos();
    let mut starts: Vec<usize> = infos.iter().map(|i| i.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let range = |start: usize| -> Range<usize> {
        let end = starts.iter().copied().find(|&s| s > start).unwrap_or(text.len());
        start..end
    };
    let mut width = 0.0;
    let glyphs = infos
        .iter()
        .zip(shaped.glyph_positions())
        .map(|(info, at)| {
            width += at.x_advance as f32 / upem;
            KrillaGlyph::new(
                GlyphId::new(info.glyph_id),
                at.x_advance as f32 / upem,
                at.x_offset as f32 / upem,
                at.y_offset as f32 / upem,
                at.y_advance as f32 / upem,
                range(info.cluster as usize),
                None,
            )
        })
        .collect();
    Piece { font, text, glyphs, width }
}

/// The pieces of one line from left to right, and whether it reads from the right.
fn pieces(fonts: &[Loaded], style: Style, line: &str, missing: &mut bool) -> (Vec<Piece>, bool) {
    let has = |font: usize, c: char| fonts[font].face.glyph_index(c).is_some();
    let order = chain(style);
    let clean: String = line
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| {
            // Joiners and direction marks have no glyph of their own and must stay.
            let mark = matches!(c, '\u{200b}'..='\u{200f}' | '\u{2066}'..='\u{2069}');
            if mark || order.iter().any(|&f| has(f, c)) {
                c
            } else {
                *missing = true;
                '?'
            }
        })
        .collect();
    let bidi = BidiInfo::new(&clean, None);
    let Some(paragraph) = bidi.paragraphs.first() else { return (vec![], false) };
    let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
    let mut out = Vec::new();
    for run in runs {
        let rtl = levels[run.start].is_rtl();
        let mut parts: Vec<(usize, String)> = Vec::new();
        for c in clean[run].chars() {
            let current = parts.last().map(|p| p.0);
            // Spaces and figures stay with the script around them.
            let keep = current.filter(|&f| !c.is_alphabetic() && has(f, c));
            let font = keep.or_else(|| order.iter().copied().find(|&f| has(f, c))).unwrap_or(order[0]);
            match parts.last_mut() {
                Some(part) if part.0 == font => part.1.push(c),
                _ => parts.push((font, c.to_string())),
            }
        }
        if rtl {
            parts.reverse();
        }
        out.extend(parts.into_iter().map(|(font, text)| shape(fonts, font, text, rtl)));
    }
    (out, paragraph.level.is_rtl())
}

const WIDTH: f32 = 595.0;
const HEIGHT: f32 = 842.0;
const LEFT: f32 = 48.0;
const TOP: f32 = 56.0;
const BOTTOM: f32 = 60.0;

struct Placed {
    x: f32,
    y: f32,
    size: f32,
    piece: Piece,
}

#[derive(Default)]
pub struct Pdf {
    pages: Vec<Vec<Placed>>,
    y: f32,
    missing: bool,
    /// What was written, in logical order.
    lines: Vec<String>,
}

impl Pdf {
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    fn width(&mut self, style: Style, size: f32, text: &str) -> Result<f32> {
        let (parts, _) = pieces(fonts()?, style, text, &mut self.missing);
        Ok(parts.iter().map(|p| p.width).sum::<f32>() * size)
    }

    fn advance(&mut self, size: f32) {
        if self.pages.is_empty() || self.y + size * 1.5 > HEIGHT - BOTTOM {
            self.pages.push(Vec::new());
            self.y = TOP;
        }
        self.y += size * 1.5;
    }

    /// Places one line; `right` is the x where it ends if it is to be aligned there.
    fn place(&mut self, style: Style, size: f32, text: &str, right: Option<f32>) -> Result<()> {
        let (parts, rtl) = pieces(fonts()?, style, text, &mut self.missing);
        let total: f32 = parts.iter().map(|p| p.width).sum::<f32>() * size;
        let mut x = match right {
            Some(end) => end - total,
            None if rtl => WIDTH - LEFT - total,
            None => LEFT,
        };
        let y = self.y;
        let page = self.pages.last_mut().context("no page")?;
        for piece in parts {
            let width = piece.width * size;
            page.push(Placed { x, y, size, piece });
            x += width;
        }
        self.lines.push(text.to_string());
        Ok(())
    }

    /// Breaks at spaces; a word wider than the line (or text without spaces) is cut between characters.
    fn wrap(&mut self, style: Style, size: f32, text: &str, width: f32) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            let mut line = String::new();
            for word in paragraph.split_whitespace() {
                let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(style, size, &joined)? <= width {
                    line = joined;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                for c in word.chars() {
                    line.push(c);
                    if line.chars().count() > 20 && self.width(style, size, &line)? > width {
                        line.pop();
                        lines.push(std::mem::replace(&mut line, c.to_string()));
                    }
                }
            }
            lines.push(line);
        }
        Ok(lines)
    }

    pub fn text(&mut self, style: Style, size: f32, text: &str) -> Result<()> {
        for line in self.wrap(style, size, text, WIDTH - 2.0 * LEFT)? {
            self.advance(size);
            self.place(style, size, &line, None)?;
        }
        Ok(())
    }

    /// A label on the left and a figure flush right.
    pub fn row(&mut self, style: Style, size: f32, label: &str, value: &str) -> Result<()> {
        let room = WIDTH - 2.0 * LEFT - self.width(style, size, value)? - 16.0;
        let label = self.wrap(style, size, label, room)?;
        for (index, line) in label.iter().enumerate() {
            self.advance(size);
            self.place(style, size, line, None)?;
            if index == 0 {
                self.place(style, size, value, Some(WIDTH - LEFT))?;
            }
        }
        Ok(())
    }

    pub fn gap(&mut self) {
        self.y += 10.0;
    }

    pub fn finish(mut self) -> Result<Vec<u8>> {
        if self.missing {
            self.gap();
            self.text(Style::Text, 8.0, "Characters outside the embedded fonts are written as ?.")?;
        }
        if self.pages.is_empty() {
            self.pages.push(Vec::new());
        }
        let fonts = fonts()?;
        let count = self.pages.len();
        let mut document = Document::new();
        for (number, placed) in self.pages.into_iter().enumerate() {
            let settings = PageSettings::from_wh(WIDTH, HEIGHT).context("page size")?;
            let mut page = document.start_page_with(settings);
            let mut surface = page.surface();
            let footer = shape(fonts, 0, format!("{} / {count}", number + 1), false);
            let footer =
                Placed { x: WIDTH - LEFT - footer.width * 8.0, y: HEIGHT - 32.0, size: 8.0, piece: footer };
            for Placed { x, y, size, piece } in placed.into_iter().chain([footer]) {
                surface.draw_glyphs(
                    Point::from_xy(x, y),
                    &piece.glyphs,
                    fonts[piece.font].font.clone(),
                    &piece.text,
                    size,
                    false,
                );
            }
            surface.finish();
            page.finish();
        }
        document.finish().map_err(|e| anyhow!("cannot write the PDF: {e:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(line: &str) -> (String, bool, bool) {
        let mut missing = false;
        let (parts, rtl) = pieces(fonts().unwrap(), Style::Text, line, &mut missing);
        let glyphs = parts.iter().flat_map(|p| &p.glyphs).count();
        assert!(glyphs > 0);
        (parts.iter().map(|p| p.text.as_str()).collect(), rtl, missing)
    }

    #[test]
    fn every_promised_script_has_its_letters_and_direction() {
        for name in ["İnşaat Şirketi ğüöç", "Łódź Gęś", "Ελλάδα", "Строитель", "निर्माण", "建筑公司"]
        {
            assert!(!all(name).2, "{name}");
        }
        assert!(all("שלום בנייה").1 && all("شركة البناء").1);
        assert!(!all("Acme شركة Ltd").1);
        assert!(all("\u{10900}").2, "a script without a font is said to be missing");
        let pdf = |text: &str| {
            let mut pdf = Pdf::default();
            pdf.text(Style::Bold, 12.0, text).unwrap();
            pdf.finish().unwrap()
        };
        assert!(pdf("شركة البناء 1,000.00 — İnşaat").starts_with(b"%PDF-"));
    }
}
