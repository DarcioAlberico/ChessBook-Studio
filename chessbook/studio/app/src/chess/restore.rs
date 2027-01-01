//! Boards drawn anew inside the picture that shows them, which keeps all else
//! there is in it: a scanned page keeps its text and its other diagrams.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use sigil_chess::board::Color;
use sigil_chess::render::pieces::SQUARE_SIZE;
use sigil_chess::render::svg::{RenderOptions, render_svg};
use sigil_chess::vision::trained::shape::{Point, Quad};

/// The least a square should have, in pixels, for its piece to be sharp.
const SHARP: f64 = 40.0;

/// How many times as large a picture may get, and in how many pixels.
const LARGEST: f64 = 4.0;
const MOST: f64 = 16e6;

/// How good a JPEG is written, in hundredths.
const QUALITY: u8 = 90;

/// A board to draw, and where it lies in the picture.
#[derive(Clone, Debug)]
pub struct Place {
    pub quad: Quad,
    pub fen: String,
    pub bottom: Color,
    /// Whether the picture lies on its head, and the board with it.
    pub upside_down: bool,
}

/// What the picture that takes the place of this one is called.
pub fn name_for(name: &str, data: &[u8]) -> String {
    const MARK: &str = "_restored";
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.find(MARK).map_or(stem, |at| &stem[..at]);
    format!("{stem}{MARK}.{}", if is_jpeg(data) { "jpg" } else { "png" })
}

fn is_jpeg(data: &[u8]) -> bool {
    image::guess_format(data).is_ok_and(|format| format == ImageFormat::Jpeg)
}

/// The picture with these boards drawn in it, larger when its own pixels are
/// too few for that.
pub fn restored(data: &[u8], places: &[Place], options: &RenderOptions) -> Result<Vec<u8>, String> {
    restore(data, places, options).map_err(|error| error.to_string())
}

type Failure = Box<dyn std::error::Error>;

fn restore(data: &[u8], places: &[Place], options: &RenderOptions) -> Result<Vec<u8>, Failure> {
    let mut decoder = ImageReader::new(Cursor::new(data)).with_guessed_format()?.into_decoder()?;
    let side = decoder.orientation()?;
    let picture = DynamicImage::from_decoder(decoder)?;
    let is_grey = !picture.color().has_color();
    let has_alpha = picture.color().has_alpha();
    let scale = scale_for(&picture, places);
    let size = |side: u32| (f64::from(side) * scale).round() as u32;
    let mut pixels = if scale > 1.0 {
        let (width, height) = (size(picture.width()), size(picture.height()));
        picture.resize_exact(width, height, FilterType::CatmullRom).into_rgba8()
    } else {
        picture.into_rgba8()
    };
    for place in places {
        draw(&mut pixels, place, scale, options)?;
    }
    // Only now, as the places are those of the pixels in the file.
    let mut picture = DynamicImage::ImageRgba8(pixels);
    picture.apply_orientation(side);
    let has_colour = !is_grey || options_have_colour(&picture);
    let picture: DynamicImage = match (has_alpha && !is_jpeg(data), has_colour) {
        (true, _) => picture,
        (false, true) => picture.into_rgb8().into(),
        (false, false) => GrayImage::from(picture.into_luma8()).into(),
    };
    let mut new = Vec::new();
    if is_jpeg(data) {
        picture.write_with_encoder(JpegEncoder::new_with_quality(&mut new, QUALITY))?;
    } else {
        picture.write_with_encoder(PngEncoder::new(&mut new))?;
    }
    Ok(new)
}

/// Whether what was drawn on a grey picture brought colours into it.
fn options_have_colour(picture: &DynamicImage) -> bool {
    let has_colour = |pixel: &image::Rgba<u8>| {
        let [red, green, blue, _] = pixel.0;
        red != green || green != blue
    };
    picture.as_rgba8().is_some_and(|picture| picture.pixels().any(has_colour))
}

/// How many times larger the picture has to be for the smallest of its boards
/// to be sharp.
fn scale_for(picture: &DynamicImage, places: &[Place]) -> f64 {
    let smallest = places.iter().map(|place| side_of(&place.quad) / 8.0).fold(SHARP, f64::min);
    let area = f64::from(picture.width()) * f64::from(picture.height());
    let most = (MOST / area.max(1.0)).sqrt().min(LARGEST);
    // By whole numbers the text around it stays as even as it was.
    (SHARP / smallest.max(1.0)).ceil().min(most.floor()).max(1.0)
}

/// The longest side of a board.
fn side_of(quad: &Quad) -> f64 {
    let [a, b, c, d] = quad.0;
    [(a, b), (b, c), (c, d), (d, a)].map(|(a, b)| a.distance(b)).into_iter().fold(0.0, f64::max)
}

fn draw(
    pixels: &mut RgbaImage,
    place: &Place,
    scale: f64,
    options: &RenderOptions,
) -> Result<(), Failure> {
    // The page has the coordinates, and says who is to move.
    let options = RenderOptions {
        orientation: if place.bottom.is_white() { "white" } else { "black" }.into(),
        coordinates: false,
        side_to_move: "none".into(),
        caption: String::new(),
        ..options.clone()
    };
    let drawn = render_svg(&place.fen, &options).map_err(|error| error.message)?;
    let tree = Tree::from_str(&drawn.svg, &Options::default())?;
    // The drawing is the squares and the border around them.
    let (squares, border) = (8.0 * SQUARE_SIZE, options.border_width());
    let units = squares + 2.0 * border;
    let quad = Quad(place.quad.0.map(|corner| {
        // The middle of a pixel is where its number says.
        Point { x: (corner.x + 0.5) * scale - 0.5, y: (corner.y + 0.5) * scale - 0.5 }
    }));
    let mut corners = quad.0;
    if place.upside_down {
        corners.rotate_left(2);
    }
    let spread = Quad(corners).spread();
    let (start, end) = (-border / squares, 1.0 + border / squares);

    let side = (side_of(&quad) * units / squares).ceil().max(8.0) as u32;
    let mut board = Pixmap::new(side, side).ok_or("there is no room for the board")?;
    // Its own size is in millimetres.
    let zoom = side as f32 / tree.size().width();
    resvg::render(&tree, Transform::from_scale(zoom, zoom), &mut board.as_mut());

    let outer = [(start, start), (end, start), (end, end), (start, end)];
    let outer = Quad(outer.map(|(across, down)| spread.at(across, down))).frame();
    let within = |place: f64, size: u32| place.clamp(0.0, f64::from(size)) as u32;
    let columns = within(outer.left - 1.0, pixels.width())
        ..within(outer.left + outer.width + 2.0, pixels.width());
    let rows = within(outer.top - 1.0, pixels.height())
        ..within(outer.top + outer.height + 2.0, pixels.height());
    for y in rows {
        for x in columns.clone() {
            let here = Point { x: f64::from(x), y: f64::from(y) };
            let Some(at) = spread.back(here) else { return Ok(()) };
            let pixel = |share: f64| (share * squares + border) / units * f64::from(side);
            let (across, down) = (pixel(at.x), pixel(at.y));
            // The pixels at the edge are only partly of the board.
            let inside = |at: f64| (at + 0.5).min(f64::from(side) - at + 0.5).clamp(0.0, 1.0);
            let share = inside(across) * inside(down);
            if share <= 0.0 {
                continue;
            }
            let new = sampled(&board, across - 0.5, down - 0.5);
            let old = &mut pixels.get_pixel_mut(x, y).0;
            for (old, new) in old.iter_mut().zip(new) {
                *old = (f64::from(*old) * (1.0 - share) + new * share).round() as u8;
            }
        }
    }
    Ok(())
}

/// The colour between four pixels. A board has no holes, so that it does not
/// matter that they are premultiplied.
fn sampled(board: &Pixmap, x: f64, y: f64) -> [f64; 4] {
    let last = f64::from(board.width() - 1);
    let (x, y) = (x.clamp(0.0, last), y.clamp(0.0, last));
    let (left, top) = (x.floor(), y.floor());
    let mut mean = [0.0; 4];
    for (down, across) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let share = (1.0 - (x - left - across).abs()) * (1.0 - (y - top - down).abs());
        let place = ((left + across).min(last) as u32, (top + down).min(last) as u32);
        let Some(pixel) = board.pixel(place.0, place.1) else { continue };
        let pixel = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()];
        for (sum, level) in mean.iter_mut().zip(pixel) {
            *sum += f64::from(level) * share;
        }
    }
    mean
}

#[cfg(test)]
mod tests {
    use sigil_chess::vision::decode::decode;
    use sigil_chess::vision::detect::Hints;
    use sigil_chess::vision::trained::{read_by_both, read_each};

    use super::*;

    const MIDDLE: &str = "r2q1rk1/pp2bppp/2n1bn2/3p4/3N4/2N1B3/PPP1BPPP/R2Q1RK1";

    fn grey(level: u8) -> GrayImage {
        GrayImage::from_pixel(400, 300, image::Luma([level]))
    }

    fn bytes(picture: &GrayImage, format: ImageFormat) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        picture.write_to(&mut data, format).unwrap();
        data.into_inner()
    }

    fn place(corners: [(f64, f64); 4]) -> Place {
        Place {
            quad: Quad(corners.map(|(x, y)| Point { x, y })),
            fen: format!("{MIDDLE} w - - 0 1"),
            bottom: Color::White,
            upside_down: false,
        }
    }

    const STRAIGHT: [(f64, f64); 4] =
        [(100.0, 50.0), (299.0, 50.0), (299.0, 249.0), (100.0, 249.0)];

    #[test]
    fn a_board_is_drawn_where_it_was_and_all_else_stays() {
        let data = bytes(&grey(200), ImageFormat::Png);
        for corners in [
            STRAIGHT,
            [(110.0, 50.0), (299.0, 62.0), (288.0, 249.0), (100.0, 238.0)],
            [(110.0, 50.0), (290.0, 55.0), (299.0, 249.0), (100.0, 240.0)],
        ] {
            let place = place(corners);
            let new =
                restored(&data, std::slice::from_ref(&place), &RenderOptions::default()).unwrap();
            let picture = image::load_from_memory(&new).unwrap().into_rgb8();
            // The squares were of 25 pixels.
            assert_eq!(picture.dimensions(), (800, 600));
            for (x, y) in [(20, 20), (780, 300), (400, 585), (180, 300)] {
                assert_eq!(picture.get_pixel(x, y).0, [200; 3], "{x} {y}");
            }
            // Every square has its shade where it lies, near its corner: a piece
            // does not reach there.
            let spread = place.quad.spread();
            for square in 0..64 {
                let (row, column) = (square / 8, square % 8);
                let share = |at: i32| (f64::from(at) + 0.1) / 8.0;
                let at = spread.at(share(column), share(row));
                let pixel = picture.get_pixel((at.x * 2.0) as u32, (at.y * 2.0) as u32).0;
                let wanted =
                    if (row + column) % 2 == 0 { [0xF0, 0xD9, 0xB5] } else { [0xB5, 0x88, 0x63] };
                let off = pixel.iter().zip(wanted).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                assert!(off < 12, "{corners:?}, square {square}: {pixel:?}");
            }
            if corners == STRAIGHT {
                let found = read_by_both(decode(&new, "a.png").unwrap().view(), Hints::default());
                assert_eq!(found.placement, MIDDLE, "{:?}", found.warnings);
                assert!(found.is_part && found.template_set.starts_with("vector"));
                for (new, old) in found.corners().unwrap().0.into_iter().zip(place.quad.0) {
                    let off = (new.x / 2.0 - old.x).abs().max((new.y / 2.0 - old.y).abs());
                    assert!(off < 3.0, "{new:?} {old:?}");
                }
            }
        }
    }

    #[test]
    fn a_board_on_its_head_stays_so() {
        let data = bytes(&grey(200), ImageFormat::Png);
        let options = RenderOptions::default();
        let place = place(STRAIGHT);
        let upright = restored(&data, std::slice::from_ref(&place), &options).unwrap();
        let over = Place { upside_down: true, ..place.clone() };
        let over = restored(&data, &[over], &options).unwrap();
        let [upright, over] =
            [upright, over].map(|data| image::load_from_memory(&data).unwrap().into_rgb8());
        let side = 2 * (100 + 299);
        let apart = |x: u32, y: u32| {
            let (one, other) = (upright.get_pixel(x, y), over.get_pixel(side - x + 1, 599 - y));
            one.0.iter().zip(other.0).map(|(a, b)| a.abs_diff(b)).max().unwrap()
        };
        let far = (210..590).flat_map(|y| (210..590).map(move |x| (x, y)));
        let far = far.filter(|(x, y)| apart(*x, *y) > 60).count();
        assert!(far < 2000, "{far} pixels are others");
    }

    #[test]
    fn a_picture_stays_of_its_kind_and_of_its_size_when_that_is_enough() {
        let big = image::imageops::resize(&grey(200), 1600, 1200, FilterType::Nearest);
        let place = place(STRAIGHT.map(|(x, y)| (x * 4.0, y * 4.0)));
        let plain = RenderOptions {
            light: "#FFFFFF".into(),
            dark: "#AAAAAA".into(),
            piece_dark: "#222222".into(),
            ..RenderOptions::default()
        };
        for (format, name, options, has_color) in [
            (ImageFormat::Jpeg, "p_restored.jpg", &plain, false),
            (ImageFormat::Png, "p_restored.png", &plain, false),
            (ImageFormat::Gif, "p_restored.png", &RenderOptions::default(), true),
        ] {
            let data = if format == ImageFormat::Gif {
                let mut data = Cursor::new(Vec::new());
                let colours = DynamicImage::from(big.clone()).into_rgba8();
                colours.write_to(&mut data, format).unwrap();
                data.into_inner()
            } else {
                bytes(&big, format)
            };
            assert_eq!(name_for("p.x", &data), name);
            assert_eq!(name_for("p_restored0001.x", &data), name);
            let new = restored(&data, std::slice::from_ref(&place), options).unwrap();
            let picture = image::load_from_memory(&new).unwrap();
            assert_eq!((picture.width(), picture.height()), (1600, 1200));
            assert_eq!(picture.color().has_color(), has_color, "{name}");
            assert_eq!(is_jpeg(&new), format == ImageFormat::Jpeg);
        }
        assert!(restored(b"nothing", &[place], &plain).is_err());
    }

    #[test]
    fn every_board_of_a_page_is_drawn_anew() {
        let data = bytes(&grey(200), ImageFormat::Png);
        let left = place([(20.0, 60.0), (179.0, 60.0), (179.0, 219.0), (20.0, 219.0)]);
        let right = Place {
            quad: left.quad.shifted(200.0, 0.0),
            fen: "8/2k5/3p4/p2P1p2/P2P1P2/8/4K3/8 w - - 0 1".into(),
            ..left.clone()
        };
        let new = restored(&data, &[left, right], &RenderOptions::default()).unwrap();
        let found = read_each(decode(&new, "a.png").unwrap().view(), Hints::default());
        let placements: Vec<&str> = found.iter().map(|it| it.placement.as_str()).collect();
        assert_eq!(placements, [MIDDLE, "8/2k5/3p4/p2P1p2/P2P1P2/8/4K3/8"]);
    }
}
