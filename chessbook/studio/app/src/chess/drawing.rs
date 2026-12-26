//! Drawings as the window shows them: SVG made into pictures.

use std::sync::{Arc, LazyLock};

use eframe::egui::{
    ColorImage, Context, FontDefinitions, Id, TextureHandle, TextureOptions, Vec2, vec2,
};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree, fontdb};
use sigil_chess::render::pieces::{PIECE_KEYS, SQUARE_SIZE};
use sigil_chess::render::svg::shape_svg;

/// The letters beside a board. A diagram asks for whatever serif there is, and
/// going through every font of the system for it takes a second.
static FONTS: LazyLock<Arc<fontdb::Database>> = LazyLock::new(|| {
    let mut fonts = fontdb::Database::new();
    for font in FontDefinitions::default().font_data.values() {
        fonts.load_font_data(font.font.as_ref().as_ref().to_vec());
    }
    let family = fonts.faces().find_map(|face| {
        let (family, _) = face.families.first()?;
        family.starts_with("Ubuntu").then(|| family.clone())
    });
    if let Some(family) = family {
        fonts.set_serif_family(family);
    }
    fonts.into()
});

/// Draws `svg` this many pixels wide.
pub fn picture(ctx: &Context, name: &str, svg: &str, width: u32) -> Option<TextureHandle> {
    picture_in(ctx, name, svg, width, FONTS.clone())
}

fn picture_in(
    ctx: &Context,
    name: &str,
    svg: &str,
    width: u32,
    fonts: Arc<fontdb::Database>,
) -> Option<TextureHandle> {
    let options = Options { fontdb: fonts, ..Options::default() };
    let tree = Tree::from_str(svg, &options).ok()?;
    let size = tree.size();
    let scale = width as f32 / size.width();
    let mut pixels = Pixmap::new(width, (size.height() * scale).round() as u32)?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
    let size = [pixels.width() as usize, pixels.height() as usize];
    let image = ColorImage::from_rgba_premultiplied(size, pixels.data());
    Some(ctx.load_texture(name, image, TextureOptions::LINEAR))
}

/// A drawing on the screen, made again only when it is another or is shown in
/// another size.
#[derive(Default)]
pub struct Shown {
    svg: String,
    width: u32,
    texture: Option<TextureHandle>,
}

impl Shown {
    /// The picture of `svg` with room for `space`, and the size to show it in.
    pub fn update(
        &mut self,
        ctx: &Context,
        svg: &str,
        proportion: f32,
        space: Vec2,
    ) -> Option<(&TextureHandle, Vec2)> {
        self.update_with(ctx, svg, &[], proportion, space)
    }

    /// The same for one that is written in a font of its own.
    pub fn update_with(
        &mut self,
        ctx: &Context,
        svg: &str,
        font: &[u8],
        proportion: f32,
        space: Vec2,
    ) -> Option<(&TextureHandle, Vec2)> {
        let width = space.x.min(space.y / proportion).max(16.0);
        let pixels = (width * ctx.pixels_per_point()).round() as u32;
        if self.svg != svg || self.width != pixels {
            let fonts = if font.is_empty() { FONTS.clone() } else { only(font).into() };
            self.texture = picture_in(ctx, "drawing", svg, pixels, fonts);
            (self.svg, self.width) = (svg.into(), pixels);
        }
        Some((self.texture.as_ref()?, vec2(width, width * proportion)))
    }
}

fn only(font: &[u8]) -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_data(font.to_vec());
    fonts
}

/// Rows of characters of a chess font as a square drawing.
pub fn sheet_of(font: &[u8], rows: &[String], height: f64, spacing: f64) -> Option<String> {
    const SIZE: f64 = 40.0;
    // What the font calls itself, which its profile may have otherwise.
    let family = only(font).faces().next()?.families.first()?.0.clone();
    let whole = SIZE * height * rows.len() as f64;
    let mut text = String::new();
    for (index, row) in rows.iter().enumerate() {
        let y = SIZE * (height * index as f64 + 1.0);
        text += &format!(
            "<text x=\"{}\" y=\"{y}\" text-anchor=\"middle\" xml:space=\"preserve\">{}</text>",
            whole / 2.0,
            escape(row)
        );
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {whole} {whole}\" \
         width=\"{whole}\" height=\"{whole}\"><rect width=\"100%\" height=\"100%\" \
         fill=\"#ffffff\"/><g font-family=\"{}\" font-size=\"{SIZE}\" \
         letter-spacing=\"{}\">{text}</g></svg>",
        escape(&family),
        spacing * SIZE
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// The twelve pieces in one size.
pub struct Pieces {
    side: u32,
    textures: Vec<(char, TextureHandle)>,
}

impl Pieces {
    /// The pieces for squares of `side` points. Every board shares them.
    pub fn of(ctx: &Context, side: f32) -> Arc<Pieces> {
        // A little larger than asked for, so that dragging the edge of the
        // window does not draw them anew at every step.
        let side = ((side * ctx.pixels_per_point()).ceil() as u32).next_multiple_of(8).max(8);
        let id = Id::unique("chess pieces");
        let present = ctx.data(|data| data.get_temp::<Arc<Pieces>>(id));
        if let Some(pieces) = present.filter(|pieces| pieces.side == side) {
            return pieces;
        }
        let draw = |key: char, is_white: bool| {
            let symbol = if is_white { key } else { key.to_ascii_lowercase() };
            Some((symbol, picture(ctx, "piece", &piece_svg(key, is_white), side)?))
        };
        let textures =
            PIECE_KEYS.iter().flat_map(|&key| [draw(key, true), draw(key, false)]).flatten();
        let pieces = Arc::new(Pieces { side, textures: textures.collect() });
        ctx.data_mut(|data| data.insert_temp(id, pieces.clone()));
        pieces
    }

    pub fn texture(&self, symbol: char) -> Option<&TextureHandle> {
        self.textures.iter().find(|(piece, _)| *piece == symbol).map(|(_, texture)| texture)
    }
}

/// A piece as the diagrams of the books have it.
fn piece_svg(key: char, is_white: bool) -> String {
    let (fill, detail) = if is_white { ("#ffffff", "#000000") } else { ("#000000", "#ffffff") };
    let shapes = sigil_chess::render::pieces::piece_shapes(key.encode_utf8(&mut [0; 4]));
    let shapes: String =
        shapes.unwrap_or_default().iter().map(|shape| shape_svg(shape, detail)).collect();
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {SQUARE_SIZE} {SQUARE_SIZE}" width="{SQUARE_SIZE}" height="{SQUARE_SIZE}" stroke-width="1.2" stroke-linejoin="round"><g fill="{fill}" stroke="#000000">{shapes}</g></svg>"##
    )
}

#[cfg(test)]
mod tests {
    use sigil_chess::board::STARTING_FEN;
    use sigil_chess::render::svg::{RenderOptions, render_svg};

    use super::*;

    fn draw(svg: &str) -> Pixmap {
        let options = Options { fontdb: FONTS.clone(), ..Options::default() };
        let tree = Tree::from_str(svg, &options).unwrap();
        let mut pixels = Pixmap::new(400, 400).unwrap();
        resvg::render(&tree, Transform::identity(), &mut pixels.as_mut());
        pixels
    }

    #[test]
    fn the_letters_beside_a_board_are_drawn() {
        let options = RenderOptions { coordinates: true, ..RenderOptions::default() };
        let svg = render_svg(STARTING_FEN, &options).unwrap().svg;
        let without = svg.split("<text").next().unwrap().to_string() + "</svg>";
        assert_ne!(draw(&svg).data(), draw(&without).data());
    }

    #[test]
    fn every_piece_is_drawn_once_per_size() {
        let ctx = Context::default();
        let pieces = Pieces::of(&ctx, 40.0);
        assert!("KQRBNPkqrbnp".chars().all(|symbol| pieces.texture(symbol).is_some()));
        assert!(Arc::ptr_eq(&pieces, &Pieces::of(&ctx, 39.0)));
        assert!(!Arc::ptr_eq(&pieces, &Pieces::of(&ctx, 60.0)));
    }
}
