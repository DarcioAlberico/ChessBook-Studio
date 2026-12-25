//! Characters of installed fonts as pixels, the way FreeType draws them.
//!
//! The outline comes hinted from skrifa, which follows FreeType's interpreter
//! and auto-hinter. It is filled here with FreeType's own exact-area method
//! (`ftgrays.c`), so that a chess font looks the same to this program as to the
//! many others that draw through FreeType.

use std::path::Path;

use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, HintingInstance, HintingOptions, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::tables::cmap::PlatformId;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::array::Grey;

/// A font file at one size in pixels.
pub struct Font<'a> {
    font: FontRef<'a>,
    hinting: HintingInstance,
    size: Size,
    is_symbol: bool,
    /// Height of a line above and below the baseline.
    pub ascent: i32,
    pub descent: i32,
}

impl<'a> Font<'a> {
    /// The first font of a file. `None` when it cannot be used.
    pub fn new(data: &'a [u8], size: u16, is_symbol: bool) -> Option<Font<'a>> {
        let font = FontRef::from_index(data, 0).ok()?;
        let outlines = font.outline_glyphs();
        let (ascent, descent) = line_height(&font, size)?;
        let size = Size::new(f32::from(size));
        let options = HintingOptions::default();
        let hinting =
            HintingInstance::new(&outlines, size, LocationRef::default(), options).ok()?;
        Some(Font { font, hinting, size, is_symbol, ascent, descent })
    }

    /// A symbol font keeps its characters in the private use area.
    fn glyph(&self, character: char) -> GlyphId {
        let code = u32::from(character);
        let mapped = if self.is_symbol {
            let look_up = |code| {
                let cmap = self.font.cmap().ok()?;
                let record = cmap.encoding_records().iter().find(|record| {
                    record.platform_id() == PlatformId::Windows && record.encoding_id() == 0
                })?;
                record.subtable(cmap.offset_data()).ok()?.map_codepoint(code)
            };
            look_up(code)
                .filter(|glyph: &GlyphId| glyph.to_u32() != 0)
                .or_else(|| look_up(0xF000 + code).filter(|_| code < 0x100))
        } else {
            self.font.charmap().map(code)
        };
        mapped.unwrap_or_default()
    }

    /// How far a character moves the pen, in 64ths of a pixel. The width comes
    /// from the design, not from the hinted outline, as text is laid out so.
    pub fn advance(&self, character: char) -> f32 {
        let metrics = self.font.glyph_metrics(self.size, LocationRef::default());
        let advance = metrics.advance_width(self.glyph(character)).unwrap_or_default();
        (advance * 64.0).round() / 64.0
    }

    /// A character in black on white, its line's top left corner at `(x, y)`.
    pub fn draw(&self, character: char, height: usize, width: usize, (x, y): (i32, i32)) -> Grey {
        // The outline may reach outside the picture on every side.
        let mut raster = Raster::new(height, width, (x, y + self.ascent));
        if let Some(glyph) = self.font.outline_glyphs().get(self.glyph(character)) {
            // A glyph that cannot be drawn leaves its square blank.
            let _ = glyph.draw(DrawSettings::hinted(&self.hinting, false), &mut raster);
        }
        raster.finish()
    }
}

/// The ascent and descent FreeType settles on, in whole pixels.
fn line_height(font: &FontRef, size: u16) -> Option<(i32, i32)> {
    /// The font asks for its typographic metrics.
    const USE_TYPO_METRICS: u16 = 1 << 7;
    let head = font.head().ok()?;
    let line = font.hhea().ok()?;
    let mut metrics = (i32::from(line.ascender().to_i16()), i32::from(line.descender().to_i16()));
    if let Ok(os2) = font.os2() {
        let typographic = (i32::from(os2.s_typo_ascender()), i32::from(os2.s_typo_descender()));
        let windows = (i32::from(os2.us_win_ascent()), -i32::from(os2.us_win_descent()));
        if os2.fs_selection().bits() & USE_TYPO_METRICS != 0 {
            metrics = typographic;
        } else if metrics == (0, 0) {
            metrics = if typographic == (0, 0) { windows } else { typographic };
        }
    }
    let units = i64::from(head.units_per_em()).max(1);
    let scale = ((i64::from(size) << 22) + units / 2) / units;
    let scaled = |units: i32| {
        let product = i64::from(units) * scale;
        ((product.abs() + 0x8000) >> 16) * product.signum()
    };
    let (ascent, descent) = (scaled(metrics.0), scaled(metrics.1));
    Some((((ascent + 63) >> 6) as i32, (-(descent >> 6)) as i32))
}

/// Reads a font file; an absent or unreadable one is no font.
pub fn read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

/// Bits of a position inside a pixel.
const PIXEL_BITS: u32 = 8;
const PIXEL: i64 = 1 << PIXEL_BITS;

/// FreeType's anti-aliasing rasteriser: every pixel gets the exact share of it
/// that the outline covers. Coordinates grow upwards, 256 to a pixel.
struct Raster {
    height: usize,
    width: usize,
    /// The baseline's start in the picture.
    origin: (i32, i32),
    /// For each pixel, twice the area to the left of the outline within it, and
    /// the height the outline climbs; one more column gathers what lies left.
    cells: Vec<(i64, i64)>,
    pen: (i64, i64),
    start: (i64, i64),
    /// A curve's control and end points, until it is known what follows.
    curve: Option<[(i64, i64); 2]>,
}

impl Raster {
    fn new(height: usize, width: usize, origin: (i32, i32)) -> Raster {
        let cells = vec![(0, 0); height * (width + 1)];
        Raster { height, width, origin, cells, pen: (0, 0), start: (0, 0), curve: None }
    }

    /// Adds a piece of the outline that stays within the pixel `(x, y)`.
    fn add(&mut self, x: i64, y: i64, climb: i64, sideways: i64) {
        let row = i64::from(self.origin.1) - 1 - y;
        let column = i64::from(self.origin.0) + x;
        let (width, height) = (self.width as i64, self.height as i64);
        if climb == 0 || !(0..height).contains(&row) || column >= width {
            return;
        }
        let (column, sideways) = if column < 0 { (0, 0) } else { (column + 1, sideways) };
        let cell = &mut self.cells[(row * (width + 1) + column) as usize];
        cell.0 += climb * sideways;
        cell.1 += climb;
    }

    fn line(&mut self, to: (i64, i64)) {
        let from = std::mem::replace(&mut self.pen, to);
        let pixel = |place: i64| place >> PIXEL_BITS;
        let within = |place: i64| place & (PIXEL - 1);
        let (mut x, mut y) = (pixel(from.0), pixel(from.1));
        let end = (pixel(to.0), pixel(to.1));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        if dy == 0 {
            return;
        }
        let (mut fx, mut fy) = (within(from.0), within(from.1));
        if dx == 0 {
            while y != end.1 {
                let (exit, entry, step) = if dy > 0 { (PIXEL, 0, 1) } else { (0, PIXEL, -1) };
                self.add(x, y, exit - fy, fx * 2);
                (fy, y) = (entry, y + step);
            }
        }
        // Which side the line leaves a pixel by, and where, follows from this
        // product, which is easily carried from one pixel to the next.
        let mut product = dx * fy - dy * fx;
        let divide = |value: i64, by: i64| ((value * (0xFFFF_FFFF / by)) >> 32).max(0);
        while (x, y) != end {
            let (across, up) = (dx * PIXEL, dy * PIXEL);
            if product - across > 0 && product <= 0 {
                let exit = divide(-product, -dx);
                product -= up;
                self.add(x, y, exit - fy, fx);
                (fx, fy, x) = (PIXEL, exit, x - 1);
            } else if product - across + up > 0 && product - across <= 0 {
                product -= across;
                let exit = divide(-product, dy);
                self.add(x, y, PIXEL - fy, fx + exit);
                (fx, fy, y) = (exit, 0, y + 1);
            } else if product + up >= 0 && product - across + up <= 0 {
                product += up;
                let exit = divide(product, dx);
                self.add(x, y, exit - fy, fx + PIXEL);
                (fx, fy, x) = (0, exit, x + 1);
            } else {
                let exit = divide(product, -dy);
                product += across;
                self.add(x, y, -fy, fx + exit);
                (fx, fy, y) = (exit, PIXEL, y - 1);
            }
        }
        self.add(x, y, within(to.1) - fy, fx + within(to.0));
    }

    /// Draws the curve that was waiting for what follows it.
    fn settle(&mut self) {
        if let Some([control, to]) = self.curve.take() {
            self.arc(control, to);
        }
    }

    fn arc(&mut self, control: (i64, i64), to: (i64, i64)) {
        let from = self.pen;
        let (bx, by) = (control.0 - from.0, control.1 - from.1);
        let (ax, ay) = (to.0 - control.0 - bx, to.1 - control.1 - by);
        // Each halving brings the curve four times closer to its chords.
        let mut bend = ax.abs().max(ay.abs());
        let mut halvings = 0;
        while bend > PIXEL / 4 {
            bend >>= 2;
            halvings += 1;
        }
        if halvings == 0 {
            return self.line(to);
        }
        let shifted = |value: i64, bits: i32| {
            if bits >= 0 { value << bits } else { value >> -bits }
        };
        let turn = |a: i64| shifted(a, 33 - 2 * halvings);
        let speed = |a: i64, b: i64| shifted(b, 33 - halvings) + shifted(a, 32 - 2 * halvings);
        let (mut px, mut py) = (from.0 << 32, from.1 << 32);
        let (mut qx, mut qy) = (speed(ax, bx), speed(ay, by));
        for _ in 0..1_u64 << halvings {
            px += qx;
            py += qy;
            qx += turn(ax);
            qy += turn(ay);
            self.line((px >> 32, py >> 32));
        }
    }

    /// The covered share of every pixel, as black on white.
    fn finish(mut self) -> Grey {
        self.close();
        let mut data = Vec::with_capacity(self.height * self.width);
        for row in self.cells.chunks_exact(self.width + 1) {
            let mut cover = row[0].1;
            for &(area, climb) in &row[1..] {
                cover += climb;
                let share = (cover * PIXEL * 2 - area) >> (PIXEL_BITS + 1);
                let share = if share < 0 { !share } else { share };
                data.push(255.0 - share.min(255) as f64);
            }
        }
        Grey::new(self.height, self.width, data)
    }
}

/// A font coordinate in 256ths of a pixel; it comes in 64ths. Nothing sensible
/// lies further out than 16 bits of pixels, and the arithmetic counts on it.
fn fixed(x: f32, y: f32) -> (i64, i64) {
    let fixed = |place: f32| (place.clamp(-32767.0, 32767.0) * 64.0) as i64 * 4;
    (fixed(x), fixed(y))
}

impl OutlinePen for Raster {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.pen = fixed(x, y);
        self.start = self.pen;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.settle();
        self.line(fixed(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (control, to) = (fixed(cx, cy), fixed(x, y));
        // Between two controls the font may leave out the point halfway, which
        // comes here rounded towards zero, where FreeType rounds down.
        if let Some([before, end]) = self.curve.take() {
            let sum = (before.0 + control.0, before.1 + control.1);
            let is_half = (sum.0 / 8 * 4, sum.1 / 8 * 4) == end;
            self.arc(before, if is_half { ((sum.0 >> 3) * 4, (sum.1 >> 3) * 4) } else { end });
        }
        self.curve = Some([control, to]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.settle();
        let mut arcs = vec![[self.pen, fixed(ax, ay), fixed(bx, by), fixed(x, y)]];
        while let Some([start, a, b, end]) = arcs.pop() {
            let bend = |start: i64, a: i64, b: i64, end: i64| {
                (2 * start - 3 * a + end).abs().max((start - 3 * b + 2 * end).abs())
            };
            let bend = bend(start.0, a.0, b.0, end.0).max(bend(start.1, a.1, b.1, end.1));
            // Two flat halves are drawn in order, so the later one waits below.
            if bend <= PIXEL / 2 || arcs.len() > 32 {
                self.line(end);
                continue;
            }
            let split = |start: i64, a: i64, b: i64, end: i64| {
                let (first, middle, last) = (start + a, a + b, b + end);
                let (left, right) = (first + middle, middle + last);
                [first >> 1, left >> 2, (left + right) >> 3, right >> 2, last >> 1]
            };
            let xs = split(start.0, a.0, b.0, end.0);
            let ys = split(start.1, a.1, b.1, end.1);
            let at = |index: usize| (xs[index], ys[index]);
            arcs.push([at(2), at(3), at(4), end]);
            arcs.push([start, at(0), at(1), at(2)]);
        }
    }

    fn close(&mut self) {
        self.settle();
        self.line(self.start);
    }
}
