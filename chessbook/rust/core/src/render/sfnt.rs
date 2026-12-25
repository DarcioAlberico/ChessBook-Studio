//! Reading, cutting down and writing OpenType fonts.
//!
//! Only what embedding a chess font needs. Fonts come from the user's machine
//! and some are damaged, so every offset is checked and a damaged part costs
//! that part, not the font.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};

type Tag = [u8; 4];

fn font_error(message: &str) -> Error {
    Error::new("TTLibError", message)
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|value| value as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16_at(data, at)?) << 16 | u32::from(u16_at(data, at.checked_add(2)?)?))
}

fn put_u16(data: &mut [u8], at: usize, value: u16) {
    if let Some(field) = data.get_mut(at..at + 2) {
        field.copy_from_slice(&value.to_be_bytes());
    }
}

/// Character code to glyph. Glyph 0, the missing one, is never mapped to.
pub type CharacterMap = BTreeMap<u32, u16>;

/// A font, as its tables.
pub struct Font<'d> {
    version: u32,
    tables: BTreeMap<Tag, &'d [u8]>,
}

impl<'d> Font<'d> {
    /// Reads the table directory; of a collection, that of its first font.
    pub fn parse(data: &'d [u8]) -> Result<Font<'d>> {
        let truncated = || font_error("Not a TrueType or OpenType font (not enough data)");
        let mut start = 0;
        if data.starts_with(b"ttcf") {
            start = u32_at(data, 12).ok_or_else(truncated)? as usize;
        }
        let version = u32_at(data, start).ok_or_else(truncated)?;
        if ![0x0001_0000, 0x7472_7565, 0x4f54_544f].contains(&version) {
            return Err(font_error("Not a TrueType or OpenType font (bad sfntVersion)"));
        }
        let count = u16_at(data, start + 4).ok_or_else(truncated)?;
        let mut tables = BTreeMap::new();
        for index in 0..usize::from(count) {
            let record = data.get(start + 12 + index * 16..).ok_or_else(truncated)?;
            let (Some(offset), Some(length)) = (u32_at(record, 8), u32_at(record, 12)) else {
                return Err(truncated());
            };
            let (offset, length) = (offset as usize, length as usize);
            // A table that runs past the end keeps what there is of it.
            let end = offset.saturating_add(length).min(data.len());
            if let Some(table) = data.get(offset..end) {
                tables.insert([record[0], record[1], record[2], record[3]], table);
            }
        }
        Ok(Font { version, tables })
    }

    fn table(&self, tag: &Tag) -> Option<&'d [u8]> {
        self.tables.get(tag).copied()
    }

    fn required(&self, tag: &Tag) -> Result<&'d [u8]> {
        self.table(tag)
            .ok_or_else(|| Error::new("KeyError", format!("'{}'", String::from_utf8_lossy(tag))))
    }

    pub fn glyph_count(&self) -> u16 {
        self.table(b"maxp").and_then(|maxp| u16_at(maxp, 4)).unwrap_or(0)
    }

    /// Every character map that can be read.
    ///
    /// Each is decoded on its own. Two of the shipped profiles are for fonts
    /// whose Windows subtable is malformed beside a sound Macintosh one that
    /// says the same thing.
    pub fn character_maps(&self) -> Vec<CharacterMap> {
        let Some(cmap) = self.table(b"cmap") else { return Vec::new() };
        let count = u16_at(cmap, 2).unwrap_or(0);
        (0..usize::from(count))
            .filter_map(|index| u32_at(cmap, 4 + index * 8 + 4))
            .filter_map(|offset| character_map(cmap.get(offset as usize..)?))
            .map(|mut map| {
                map.retain(|_, glyph| (1..self.glyph_count()).contains(glyph));
                map
            })
            .filter(|map| !map.is_empty())
            .collect()
    }

    /// The family names, lower-cased, in every language the font gives them.
    pub fn family_names(&self) -> Vec<String> {
        let Some(name) = self.table(b"name") else { return Vec::new() };
        let count = u16_at(name, 2).unwrap_or(0);
        let strings = usize::from(u16_at(name, 4).unwrap_or(0));
        (0..usize::from(count))
            .filter_map(|index| {
                let record = name.get(6 + index * 12..)?;
                if u16_at(record, 6)? != 1 {
                    return None;
                }
                let start = strings + usize::from(u16_at(record, 10)?);
                let text = name.get(start..start + usize::from(u16_at(record, 8)?))?;
                let text = if u16_at(record, 0)? == 1 {
                    text.iter().map(|&byte| char::from(byte)).collect()
                } else {
                    let units =
                        text.as_chunks::<2>().0.iter().map(|&pair| u16::from_be_bytes(pair));
                    char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect::<String>()
                };
                Some(text.trim().to_lowercase())
            })
            .collect()
    }

    /// A font with only the glyphs `characters` names, addressed by them.
    pub fn subset(&self, characters: &CharacterMap) -> Result<Vec<u8>> {
        let mut kept: BTreeSet<u16> = characters.values().copied().collect();
        kept.insert(0);
        let mut tables: BTreeMap<Tag, Vec<u8>> = BTreeMap::new();
        let extents = if self.tables.contains_key(b"glyf") {
            self.subset_outlines(&mut kept, &mut tables)?
        } else {
            self.subset_postscript(&kept, &mut tables)?;
            Vec::new()
        };
        let renumbered: BTreeMap<u16, u16> = kept.iter().copied().zip(0..).collect();

        self.metrics(&kept, &extents, &mut tables)?;
        tables.insert(*b"cmap", write_character_map(characters, &renumbered));
        tables.insert(*b"post", self.post());
        if let Some(name) = self.table(b"name") {
            tables.insert(*b"name", english_names(name).unwrap_or_else(|| vec![0, 0, 0, 0, 0, 6]));
        }
        if let Some(os2) = self.table(b"OS/2") {
            tables.insert(*b"OS/2", describe_coverage(os2, characters));
        }
        if let Some(gasp) = self.table(b"gasp") {
            tables.insert(*b"gasp", gasp.to_vec());
        }
        if let Some(kern) = self.table(b"kern").and_then(|kern| subset_kerning(kern, &renumbered)) {
            tables.insert(*b"kern", kern);
        }
        Ok(write_font(self.version, tables))
    }

    /// The glyph's bytes, or nothing where the font has nothing usable.
    fn outline(&self, glyph: u16) -> Option<&'d [u8]> {
        let (loca, glyf) = (self.table(b"loca")?, self.table(b"glyf")?);
        let glyph = usize::from(glyph);
        let is_long = u16_at(self.table(b"head")?, 50)? != 0;
        let offset = |index: usize| match is_long {
            true => u32_at(loca, index * 4).map(|offset| offset as usize),
            false => u16_at(loca, index * 2).map(|offset| usize::from(offset) * 2),
        };
        let start = offset(glyph)?;
        let end = offset(glyph + 1)?.min(glyf.len());
        glyf.get(start..end)
    }

    /// TrueType outlines: `glyf` and `loca`, with `head` and `maxp` to match.
    ///
    /// The hinting programs go. They tune stems to a pixel grid at text sizes,
    /// a diagram glyph is set much larger, and they are the largest thing that
    /// can be dropped without changing a shape.
    ///
    /// Gives the left and right edge of each glyph kept, where it has any ink.
    fn subset_outlines(
        &self,
        kept: &mut BTreeSet<u16>,
        tables: &mut BTreeMap<Tag, Vec<u8>>,
    ) -> Result<Vec<Option<(i16, i16)>>> {
        // A composite glyph needs the glyphs it is made of.
        let mut pending: Vec<u16> = kept.iter().copied().collect();
        while let Some(glyph) = pending.pop() {
            for (at, _) in components(self.outline(glyph).unwrap_or(&[])) {
                let part = self.outline(glyph).and_then(|data| u16_at(data, at + 2));
                if let Some(part) = part.filter(|part| *part < self.glyph_count())
                    && kept.insert(part)
                {
                    pending.push(part);
                }
            }
        }

        let renumbered: BTreeMap<u16, u16> = kept.iter().copied().zip(0..).collect();
        let mut glyf = Vec::new();
        let mut offsets = vec![0u32];
        let mut bounds: Option<[i16; 4]> = None;
        let mut extents = Vec::with_capacity(kept.len());
        for &glyph in kept.iter() {
            let data = self.outline(glyph).unwrap_or(&[]);
            let outline = without_instructions(data, &renumbered);
            extents.push(outline.as_ref().and_then(|o| Some((i16_at(o, 2)?, i16_at(o, 6)?))));
            if let Some(outline) = outline {
                if let [Some(x0), Some(y0), Some(x1), Some(y1)] =
                    [2, 4, 6, 8].map(|at| i16_at(&outline, at))
                {
                    let [a, b, c, d] = bounds.unwrap_or([x0, y0, x1, y1]);
                    bounds = Some([a.min(x0), b.min(y0), c.max(x1), d.max(y1)]);
                }
                glyf.extend_from_slice(&outline);
                glyf.resize(glyf.len().next_multiple_of(2), 0);
            }
            offsets.push(glyf.len() as u32);
        }

        let is_long = glyf.len() >= 0x2_0000;
        let loca = offsets.iter().flat_map(|&offset| match is_long {
            true => offset.to_be_bytes().to_vec(),
            false => ((offset / 2) as u16).to_be_bytes().to_vec(),
        });
        tables.insert(*b"loca", loca.collect());
        if glyf.is_empty() {
            glyf.push(0);
        }
        tables.insert(*b"glyf", glyf);

        let mut head = self.required(b"head")?.to_vec();
        for (at, bound) in [36, 38, 40, 42].into_iter().zip(bounds.unwrap_or_default()) {
            put_u16(&mut head, at, bound as u16);
        }
        put_u16(&mut head, 50, u16::from(is_long));
        tables.insert(*b"head", head);

        let mut maxp = self.required(b"maxp")?.to_vec();
        put_u16(&mut maxp, 4, kept.len() as u16);
        put_u16(&mut maxp, 14, 1); // zones, then what the hinting programs use
        for at in (16..=26).step_by(2) {
            put_u16(&mut maxp, at, 0);
        }
        tables.insert(*b"maxp", maxp);
        Ok(extents)
    }

    /// PostScript outlines, through the `subsetter` crate. It drops what a PDF
    /// does not need, and the caller puts that back.
    fn subset_postscript(
        &self,
        kept: &BTreeSet<u16>,
        tables: &mut BTreeMap<Tag, Vec<u8>>,
    ) -> Result<()> {
        self.required(b"CFF ")?;
        let whole: BTreeMap<Tag, Vec<u8>> =
            self.tables.iter().map(|(tag, table)| (*tag, table.to_vec())).collect();
        let mut remapper = subsetter::GlyphRemapper::new();
        for &glyph in kept {
            remapper.remap(glyph);
        }
        let subset = subsetter::subset(&write_font(self.version, whole), 0, &remapper)
            .map_err(|error| font_error(&format!("cannot subset the font: {error}")))?;
        let subset = Font::parse(&subset)?;
        for tag in [b"CFF ", b"head", b"maxp"] {
            tables.insert(*tag, subset.required(tag)?.to_vec());
        }
        Ok(())
    }

    /// `hmtx` for the glyphs kept, and the `hhea` that sums them up.
    fn metrics(
        &self,
        kept: &BTreeSet<u16>,
        extents: &[Option<(i16, i16)>],
        tables: &mut BTreeMap<Tag, Vec<u8>>,
    ) -> Result<()> {
        let (hmtx, hhea) = (self.required(b"hmtx")?, self.required(b"hhea")?);
        let long = usize::from(u16_at(hhea, 34).unwrap_or(0)).max(1);
        let metrics: Vec<(u16, u16)> = kept
            .iter()
            .map(|&glyph| {
                let glyph = usize::from(glyph);
                let advance = u16_at(hmtx, glyph.min(long - 1) * 4).unwrap_or(0);
                let at = if glyph < long { glyph * 4 + 2 } else { long * 4 + (glyph - long) * 2 };
                (advance, u16_at(hmtx, at).unwrap_or(0))
            })
            .collect();
        // Glyphs at the end that share an advance need not repeat it.
        let last = metrics.last().map_or(0, |metric| metric.0);
        let repeated = metrics.iter().rev().take_while(|metric| metric.0 == last).count();
        let long = metrics.len() - repeated + 1;

        let mut table = Vec::with_capacity(metrics.len() * 4);
        for (index, (advance, bearing)) in metrics.iter().enumerate() {
            if index < long {
                table.extend(advance.to_be_bytes());
            }
            table.extend(bearing.to_be_bytes());
        }
        tables.insert(*b"hmtx", table);
        let mut hhea = hhea.to_vec();
        put_u16(&mut hhea, 10, metrics.iter().map(|metric| metric.0).max().unwrap_or(0));
        put_u16(&mut hhea, 34, long as u16);
        // The side bearings and the widest extent, over the glyphs with ink.
        let inked: Vec<(i32, i32, i32)> = metrics
            .iter()
            .zip(extents)
            .filter_map(|(&(advance, bearing), extent)| {
                let (left, right) = (*extent)?;
                let width = i32::from(right) - i32::from(left);
                Some((i32::from(bearing as i16), i32::from(advance), width))
            })
            .collect();
        let clamp = |value: i32| value.clamp(i16::MIN.into(), i16::MAX.into()) as i16 as u16;
        let summary = [
            inked.iter().map(|(bearing, ..)| *bearing).min(),
            inked.iter().map(|(bearing, advance, width)| advance - bearing - width).min(),
            inked.iter().map(|(bearing, _, width)| bearing + width).max(),
        ];
        for (at, value) in [12, 14, 16].into_iter().zip(summary) {
            if let Some(value) = value {
                put_u16(&mut hhea, at, clamp(value));
            }
        }
        tables.insert(*b"hhea", hhea);
        // Bit 1 of the flags: every glyph starts at its side bearing.
        if let Some(head) = tables.get_mut(b"head").filter(|_| !inked.is_empty()) {
            let is_flush = metrics
                .iter()
                .zip(extents)
                .all(|(metric, extent)| extent.is_none_or(|(left, _)| left == metric.1 as i16));
            let flags = u16_at(head, 16).unwrap_or(0) & !2;
            put_u16(head, 16, flags | if is_flush { 2 } else { 0 });
        }
        Ok(())
    }

    /// `post` in the form that carries no glyph names.
    fn post(&self) -> Vec<u8> {
        let mut post = self.table(b"post").unwrap_or(&[]).to_vec();
        post.resize(32, 0);
        post[..4].copy_from_slice(&[0, 3, 0, 0]);
        post
    }
}

/// Where a cmap subtable states its own length: offset, and whether in 32 bits.
fn declared_length(table: &[u8]) -> Option<usize> {
    match u16_at(table, 0)? {
        0 | 4 | 6 => u16_at(table, 2).map(usize::from),
        10 | 12 | 13 => u32_at(table, 4).map(|length| length as usize),
        // Mixed 8/16-bit maps are for East Asian text, never a chess font.
        _ => None,
    }
}

fn character_map(table: &[u8]) -> Option<CharacterMap> {
    let length = declared_length(table).filter(|length| *length > 0)?;
    let table = table.get(..length)?;
    let mut map = CharacterMap::new();
    match u16_at(table, 0)? {
        0 if length == 262 => {
            map.extend(table[6..].iter().zip(0..).map(|(&glyph, code)| (code, u16::from(glyph))));
        }
        4 => {
            let segments = usize::from(u16_at(table, 6)?) / 2;
            let field =
                |part: usize, segment: usize| u16_at(table, 14 + (part * segments + segment) * 2);
            // The starts follow a padding word, which the parts after share.
            let after =
                |part: usize, segment: usize| u16_at(table, 16 + (part * segments + segment) * 2);
            for segment in 0..segments.saturating_sub(1) {
                let (end, start) = (field(0, segment)?, after(1, segment)?);
                let (delta, range) = (after(2, segment)?, after(3, segment)?);
                let at = 16 + (3 * segments + segment) * 2 + usize::from(range);
                for code in start..=end {
                    let glyph = if range == 0 {
                        code.wrapping_add(delta)
                    } else {
                        match u16_at(table, at + usize::from(code - start) * 2)? {
                            0 => 0,
                            glyph => glyph.wrapping_add(delta),
                        }
                    };
                    map.insert(code.into(), glyph);
                }
            }
        }
        6 => {
            let first = u32::from(u16_at(table, 6)?);
            for index in 0..u32::from(u16_at(table, 8)?) {
                let Some(glyph) = u16_at(table, 10 + index as usize * 2) else { break };
                map.insert(first + index, glyph);
            }
        }
        10 => {
            let first = u32_at(table, 12)?;
            for (pair, code) in table.get(20..)?.as_chunks::<2>().0.iter().zip(first..) {
                map.insert(code, u16::from_be_bytes(*pair));
            }
        }
        format @ (12 | 13) => {
            for group in table.get(16..)?.as_chunks::<12>().0 {
                let (first, last) = (u32_at(group, 0)?, u32_at(group, 4)?.min(0x10_ffff));
                let glyph = u32_at(group, 8)?;
                for code in first..=last {
                    let step = if format == 12 { code - first } else { 0 };
                    let Ok(glyph) = u16::try_from(glyph.saturating_add(step)) else { break };
                    map.insert(code, glyph);
                }
            }
        }
        _ => return None,
    }
    map.retain(|_, glyph| *glyph != 0);
    Some(map)
}

const MORE_COMPONENTS: u16 = 0x0020;
const HAS_INSTRUCTIONS: u16 = 0x0100;

/// Offset and length of each component of a composite glyph; none for others.
fn components(outline: &[u8]) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    if i16_at(outline, 0).is_none_or(|contours| contours >= 0) {
        return parts;
    }
    let mut at = 10;
    while let Some(flags) = u16_at(outline, at) {
        let arguments = if flags & 0x0001 != 0 { 4 } else { 2 };
        let scale = match flags {
            _ if flags & 0x0008 != 0 => 2,
            _ if flags & 0x0040 != 0 => 4,
            _ if flags & 0x0080 != 0 => 8,
            _ => 0,
        };
        let length = 4 + arguments + scale;
        if at + length > outline.len() {
            break;
        }
        parts.push((at, length));
        at += length;
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    parts
}

/// A glyph without its hinting program, its components renumbered and its
/// bounds recomputed. Nothing for an empty glyph, or one that makes no sense.
fn without_instructions(outline: &[u8], renumbered: &BTreeMap<u16, u16>) -> Option<Vec<u8>> {
    let contours = i16_at(outline, 0)?;
    if contours == 0 {
        return None;
    }
    if contours < 0 {
        let parts = components(outline);
        let mut out = outline.get(..10)?.to_vec();
        for (index, &(at, length)) in parts.iter().enumerate() {
            let start = out.len();
            out.extend_from_slice(&outline[at..at + length]);
            let mut flags = u16_at(outline, at)? & !(HAS_INSTRUCTIONS | MORE_COMPONENTS);
            if index + 1 < parts.len() {
                flags |= MORE_COMPONENTS;
            }
            put_u16(&mut out, start, flags);
            let part = renumbered.get(&u16_at(outline, at + 2)?).copied().unwrap_or(0);
            put_u16(&mut out, start + 2, part);
        }
        return (!parts.is_empty()).then_some(out);
    }

    let ends = 10 + contours as usize * 2;
    let points = usize::from(u16_at(outline, ends - 2)?) + 1;
    let start = ends + 2 + usize::from(u16_at(outline, ends)?);
    let mut flags = Vec::with_capacity(points);
    let mut at = start;
    while flags.len() < points {
        let flag = *outline.get(at)?;
        at += 1;
        flags.push(flag);
        if flag & REPEAT != 0 {
            let repeat = usize::from(*outline.get(at)?);
            at += 1;
            flags.resize((flags.len() + repeat).min(points), flag);
        }
    }
    let mut steps = [Vec::with_capacity(points), Vec::with_capacity(points)];
    for (axis, short, same) in [(0, X_SHORT, X_SAME), (1, Y_SHORT, Y_SAME)] {
        for flag in &flags {
            let step = if flag & short != 0 {
                let size = i16::from(*outline.get(at)?);
                at += 1;
                if flag & same != 0 { size } else { -size }
            } else if flag & same != 0 {
                0
            } else {
                at += 2;
                i16_at(outline, at - 2)?
            };
            steps[axis].push(step);
        }
    }
    let [x, y] = steps.each_ref().map(|steps| {
        let mut position = 0i16;
        steps.iter().fold((i16::MAX, i16::MIN), |(low, high), step| {
            position = position.wrapping_add(*step);
            (low.min(position), high.max(position))
        })
    });
    let mut out = outline[..2].to_vec();
    out.extend([x.0, y.0, x.1, y.1].into_iter().flat_map(i16::to_be_bytes));
    out.extend_from_slice(outline.get(10..ends)?);
    out.extend([0, 0]);
    out.extend(pack_points(&flags, &steps));
    Some(out)
}

const X_SHORT: u8 = 0x02;
const Y_SHORT: u8 = 0x04;
const REPEAT: u8 = 0x08;
const X_SAME: u8 = 0x10;
const Y_SAME: u8 = 0x20;

/// Points in the shortest form the format has. Several of these fonts were
/// written without it, and packing them saves a third of what is embedded.
fn pack_points(flags: &[u8], steps: &[Vec<i16>; 2]) -> Vec<u8> {
    let mut packed: Vec<u8> = Vec::new();
    let mut coordinates = [Vec::new(), Vec::new()];
    let mut repeats = 0u8;
    let mut previous = None;
    for (index, flag) in flags.iter().enumerate() {
        // On the curve or not, and whether contours overlap.
        let mut flag = flag & 0x41;
        for (axis, short, same) in [(0, X_SHORT, X_SAME), (1, Y_SHORT, Y_SAME)] {
            let step = steps[axis][index];
            match u8::try_from(step.unsigned_abs()) {
                Ok(0) => flag |= same,
                Ok(size) => {
                    flag |= if step > 0 { short | same } else { short };
                    coordinates[axis].push(size);
                }
                Err(_) => coordinates[axis].extend(step.to_be_bytes()),
            }
        }
        if previous == Some(flag) && repeats < u8::MAX {
            if repeats > 0 {
                packed.truncate(packed.len() - 2);
                packed.push(flag | REPEAT);
            }
            repeats += 1;
            packed.push(if repeats == 1 { flag } else { repeats });
        } else {
            repeats = 0;
            packed.push(flag);
        }
        previous = Some(flag);
    }
    let [x, y] = coordinates;
    [packed, x, y].concat()
}

/// One format 4 map, listed for Windows, which is what browsers read, and for
/// the platform-independent Unicode some readers prefer.
fn write_character_map(characters: &CharacterMap, renumbered: &BTreeMap<u16, u16>) -> Vec<u8> {
    // Runs of consecutive codes with consecutive glyphs: start, end, glyph.
    let mut runs: Vec<(u16, u16, u16)> = Vec::new();
    for (&code, glyph) in characters {
        let (Ok(code), Some(&glyph)) = (u16::try_from(code), renumbered.get(glyph)) else {
            continue;
        };
        match runs.last_mut() {
            Some((start, end, first)) if *end + 1 == code && *first + (code - *start) == glyph => {
                *end = code;
            }
            _ if code == u16::MAX => {}
            _ => runs.push((code, code, glyph)),
        }
    }
    runs.push((u16::MAX, u16::MAX, 0));

    let count = runs.len() as u16;
    let selector = count.ilog2() as u16;
    let range = 2 << selector;
    let mut map: Vec<u16> =
        vec![4, 16 + 8 * count, 0, count * 2, range, selector, count * 2 - range];
    map.extend(runs.iter().map(|run| run.1));
    map.push(0);
    map.extend(runs.iter().map(|run| run.0));
    map.extend(runs.iter().map(|run| match run.0 {
        u16::MAX => 1,
        start => run.2.wrapping_sub(start),
    }));
    map.extend(runs.iter().map(|_| 0));

    let header: [u16; 10] = [0, 2, 0, 3, 0, 20, 3, 1, 0, 20];
    header.into_iter().chain(map).flat_map(u16::to_be_bytes).collect()
}

/// `name` with its English Unicode records: the ones readers look at.
fn english_names(name: &[u8]) -> Option<Vec<u8>> {
    let strings = usize::from(u16_at(name, 4)?);
    let mut records = Vec::new();
    let mut texts: Vec<u8> = Vec::new();
    let mut count = 0u16;
    for index in 0..usize::from(u16_at(name, 2)?) {
        let record = name.get(6 + index * 12..6 + index * 12 + 12)?;
        let field = |at: usize| u16_at(record, at).unwrap_or(0);
        let is_unicode = field(0) == 0 || (field(0) == 3 && [0, 1, 10].contains(&field(2)));
        let start = strings + usize::from(field(10));
        let Some(text) = name.get(start..start + usize::from(field(8))) else { continue };
        if !is_unicode || field(4) != 0x0409 {
            continue;
        }
        records.extend_from_slice(&record[..10]);
        records.extend((texts.len() as u16).to_be_bytes());
        texts.extend_from_slice(text);
        count += 1;
    }
    let mut out = Vec::with_capacity(6 + records.len() + texts.len());
    out.extend([0, 0]);
    out.extend(count.to_be_bytes());
    out.extend((6 + records.len() as u16).to_be_bytes());
    out.extend(records);
    out.extend(texts);
    Some(out)
}

/// `OS/2` with the first and last character the font now has, and without the
/// claims to scripts it no longer covers.
fn describe_coverage(os2: &[u8], characters: &CharacterMap) -> Vec<u8> {
    let mut os2 = os2.to_vec();
    let codes = || characters.keys().map(|&code| code.min(0xffff) as u16);
    put_u16(&mut os2, 64, codes().min().unwrap_or(0));
    put_u16(&mut os2, 66, codes().max().unwrap_or(0));
    let mut covered = 0u32;
    for &code in characters.keys() {
        covered |= match code {
            0x20..=0x7e => 1,
            0x80..=0xff => 1 << 1,
            0x100..=0x17f => 1 << 2,
            0x400..=0x52f => 1 << 9,
            _ => 0,
        };
    }
    if os2.len() >= 58 {
        let claimed = u32_at(&os2, 42).unwrap_or(0) & covered;
        os2[42..46].copy_from_slice(&claimed.to_be_bytes());
        os2[46..58].fill(0);
    }
    os2
}

/// Kerning between glyphs that are both still there.
fn subset_kerning(kern: &[u8], renumbered: &BTreeMap<u16, u16>) -> Option<Vec<u8>> {
    if u16_at(kern, 0)? != 0 {
        return None;
    }
    let mut out = vec![0, 0, 0, 0];
    let mut count = 0u16;
    let mut at = 4;
    for _ in 0..u16_at(kern, 2)? {
        let table = kern.get(at..)?;
        let (length, coverage) = (usize::from(u16_at(table, 2)?), u16_at(table, 4)?);
        at += length.max(6);
        if coverage >> 8 != 0 {
            continue;
        }
        let total = usize::from(u16_at(table, 6)?);
        let mut pairs: Vec<[u16; 3]> = (0..total)
            .map_while(|index| {
                let at = 14 + index * 6;
                Some([u16_at(table, at)?, u16_at(table, at + 2)?, u16_at(table, at + 4)?])
            })
            .filter_map(|[left, right, value]| {
                Some([*renumbered.get(&left)?, *renumbered.get(&right)?, value])
            })
            .collect();
        if pairs.is_empty() {
            continue;
        }
        pairs.sort_unstable();
        let size = pairs.len() as u16;
        let selector = size.ilog2() as u16;
        let range = 6u16.wrapping_shl(selector.into());
        let bytes = 14 + pairs.len() * 6;
        let header =
            [0, bytes as u16, coverage, size, range, selector, (size * 6).wrapping_sub(range)];
        out.extend(
            header.into_iter().chain(pairs.into_iter().flatten()).flat_map(u16::to_be_bytes),
        );
        count += 1;
    }
    put_u16(&mut out, 2, count);
    (count > 0).then_some(out)
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum: u32, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Puts tables together into a font file.
fn write_font(version: u32, mut tables: BTreeMap<Tag, Vec<u8>>) -> Vec<u8> {
    if let Some(adjustment) = tables.get_mut(b"head").and_then(|head| head.get_mut(8..12)) {
        adjustment.fill(0);
    }
    let count = tables.len() as u16;
    let selector = count.max(1).ilog2() as u16;
    let range = 16 << selector;
    let mut out = version.to_be_bytes().to_vec();
    let header = [count, range, selector, (count * 16).saturating_sub(range)];
    out.extend(header.into_iter().flat_map(u16::to_be_bytes));

    let mut offset = 12 + tables.len() * 16;
    let mut head_at = None;
    for (tag, table) in &tables {
        if tag == b"head" {
            head_at = Some(offset);
        }
        out.extend(tag);
        for word in [checksum(table), offset as u32, table.len() as u32] {
            out.extend(word.to_be_bytes());
        }
        offset += table.len().next_multiple_of(4);
    }
    for table in tables.values() {
        out.extend_from_slice(table);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let adjustment = 0xb1b0_afba_u32.wrapping_sub(checksum(&out));
    if let Some(field) = head_at.and_then(|at| out.get_mut(at + 8..at + 12)) {
        field.copy_from_slice(&adjustment.to_be_bytes());
    }
    out
}
