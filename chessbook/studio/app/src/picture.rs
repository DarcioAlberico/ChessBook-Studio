//! The pictures of the book, turned, cut and made larger or smaller. What was
//! done to each is kept apart from it, so that it is written only once from
//! what it was, however much is done and undone.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;
use std::sync::Arc;

use eframe::egui::{
    Button, Checkbox, Color32, ColorImage, Context, DragValue, Image, Key, Label, Modifiers, Pos2,
    Rect, RichText, ScrollArea, Sense, Slider, Stroke, StrokeKind, TextureHandle, TextureOptions,
    Ui, pos2, vec2,
};
use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{PngDecoder, PngEncoder};
use image::codecs::webp::{WebPDecoder, WebPEncoder};
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader};
use studio_book::{Book, Kind};

use crate::lang::Words;
use crate::view::told;
use crate::{Question, Studio};

/// What is done to a picture. The numbers are of its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Left,
    Right,
    Crop { x: u32, y: u32, width: u32, height: u32 },
    Resize { width: u32, height: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Do(Step),
    Undo,
    Redo,
    /// How well a JPEG is written, from 1 to 100.
    Quality(u8),
    Copy,
}

/// The quality Sigil offers.
const QUALITY: u8 = 93;

/// No picture is made larger than this.
const LARGEST: u32 = 10_000;

/// The pictures that were changed, by their paths.
#[derive(Default)]
pub struct Pictures(HashMap<String, Changed>);

struct Changed {
    /// The file as it was.
    first: Arc<[u8]>,
    steps: Vec<Step>,
    /// How many of them are done; the others were undone.
    done: usize,
    quality: u8,
    /// What was put in the book, to know whether it is still there.
    written: Arc<[u8]>,
}

impl Pictures {
    /// Has what is known follow the files to their new paths.
    pub fn follow(&mut self, moves: &BTreeMap<String, String>) {
        let present = std::mem::take(&mut self.0).into_iter();
        self.0 = present
            .map(|(path, changed)| (moves.get(&path).cloned().unwrap_or(path), changed))
            .collect();
    }

    /// What was done to a file, unless another took its place.
    fn of(&self, book: &Book, path: &str) -> Option<&Changed> {
        let changed = self.0.get(path)?;
        (book.bytes(path)? == changed.written).then_some(changed)
    }

    pub fn can_undo(&self, book: &Book, path: &str) -> bool {
        self.of(book, path).is_some_and(|it| it.done > 0)
    }

    pub fn can_redo(&self, book: &Book, path: &str) -> bool {
        self.of(book, path).is_some_and(|it| it.done < it.steps.len())
    }

    fn quality(&self, book: &Book, path: &str) -> u8 {
        self.of(book, path).map_or(QUALITY, |it| it.quality)
    }

    /// The file after something is done to it, or why it cannot be, in English.
    fn after(&mut self, book: &Book, path: &str, act: Act) -> Result<Arc<[u8]>, String> {
        let first = book.bytes(path).unwrap_or_default();
        let (first, mut steps, mut done, mut quality) = match self.of(book, path) {
            Some(it) => (it.first.clone(), it.steps.clone(), it.done, it.quality),
            None => (first, Vec::new(), 0, QUALITY),
        };
        match act {
            Act::Do(step) => {
                steps.truncate(done);
                steps.push(step);
                done += 1;
            }
            Act::Undo => done = done.saturating_sub(1),
            Act::Redo => done = (done + 1).min(steps.len()),
            Act::Quality(new) => quality = new,
            Act::Copy => {}
        }
        let written: Arc<[u8]> = if done == 0 {
            first.clone()
        } else {
            changed(&first, &steps[..done], quality)?.into()
        };
        let known = Changed { first, steps, done, quality, written: written.clone() };
        self.0.insert(path.to_string(), known);
        Ok(written)
    }
}

/// A picture as who looks at it is to see it, and the profile of its colours.
fn read(data: &[u8]) -> Result<(DynamicImage, Option<Vec<u8>>), String> {
    let read = || {
        let reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        let profile = decoder.icc_profile().unwrap_or_default();
        let side = decoder.orientation()?;
        let mut picture = DynamicImage::from_decoder(decoder)?;
        picture.apply_orientation(side);
        Ok((picture, profile))
    };
    read().map_err(|error: image::ImageError| error.to_string())
}

/// Whether there is more than one picture in the file.
fn moves(data: &[u8], format: ImageFormat) -> bool {
    let data = Cursor::new(data);
    match format {
        ImageFormat::Gif => {
            GifDecoder::new(data).is_ok_and(|it| it.into_frames().take(2).count() > 1)
        }
        ImageFormat::Png => {
            PngDecoder::new(data).and_then(|it| it.is_apng()).is_ok_and(|is_so| is_so)
        }
        ImageFormat::WebP => WebPDecoder::new(data).is_ok_and(|it| it.has_animation()),
        _ => false,
    }
}

fn changed(first: &[u8], steps: &[Step], quality: u8) -> Result<Vec<u8>, String> {
    let format = image::guess_format(first).map_err(|error| error.to_string())?;
    if moves(first, format) {
        return Err("An animated image cannot be changed here.".into());
    }
    let (mut picture, profile) = read(first)?;
    for step in steps {
        picture = match *step {
            Step::Left => picture.rotate270(),
            Step::Right => picture.rotate90(),
            Step::Crop { x, y, width, height } => picture.crop_imm(x, y, width, height),
            Step::Resize { width, height } => {
                picture.resize_exact(width, height, FilterType::Lanczos3)
            }
        };
    }
    let mut data = Vec::new();
    let done = match format {
        ImageFormat::Jpeg => {
            write(JpegEncoder::new_with_quality(&mut data, quality), &picture, profile)
        }
        ImageFormat::Png => write(PngEncoder::new(&mut data), &picture, profile),
        // It is written with no loss, which is all this can do.
        ImageFormat::WebP => write(WebPEncoder::new_lossless(&mut data), &picture, profile),
        _ => picture.write_to(&mut Cursor::new(&mut data), format),
    };
    done.map_err(|error| error.to_string())?;
    Ok(data)
}

fn write(
    mut encoder: impl ImageEncoder,
    picture: &DynamicImage,
    profile: Option<Vec<u8>>,
) -> image::ImageResult<()> {
    if let Some(profile) = profile {
        // Without it the colours are only a little less right.
        let _ = encoder.set_icc_profile(profile);
    }
    picture.write_with_encoder(encoder)
}

/// A picture ready to be drawn.
pub struct Shown {
    pub texture: TextureHandle,
    /// Its own, for the texture may be smaller.
    pub size: [u32; 2],
    is_jpeg: bool,
}

impl Shown {
    pub fn new(ctx: &Context, book: &Book, path: &str) -> Option<Shown> {
        let data = book.bytes(path)?;
        let (picture, is_jpeg) = if book.kind(path) == Kind::Drawing {
            (drawn(book, path)?, false)
        } else {
            let is_jpeg = image::guess_format(&data).is_ok_and(|it| it == ImageFormat::Jpeg);
            (read(&data).ok()?.0, is_jpeg)
        };
        let size = [picture.width(), picture.height()];
        let limit = ctx.input(|input| input.max_texture_side) as u32;
        let picture =
            if size[0].max(size[1]) > limit { picture.thumbnail(limit, limit) } else { picture };
        let texture = ctx.load_texture(path, pixels(&picture), TextureOptions::LINEAR);
        Some(Shown { texture, size, is_jpeg })
    }
}

fn pixels(picture: &DynamicImage) -> ColorImage {
    let picture = picture.to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, &picture)
}

/// How a drawing is read: what it shows of other files is looked for in the
/// book, and never on the disk or in the network.
pub fn drawing_options<'a>(book: &'a Book, path: &'a str) -> resvg::usvg::Options<'a> {
    use resvg::usvg::{ImageHrefResolver, ImageKind, Options};
    let find = move |link: &str, _: &Options| {
        let folder = studio_book::path::folder(path);
        let data = book.bytes(&studio_book::path::resolve(folder, link)?)?;
        let data = Arc::new(data.to_vec());
        match image::guess_format(&data).ok()? {
            ImageFormat::Jpeg => Some(ImageKind::JPEG(data)),
            ImageFormat::Png => Some(ImageKind::PNG(data)),
            ImageFormat::Gif => Some(ImageKind::GIF(data)),
            ImageFormat::WebP => Some(ImageKind::WEBP(data)),
            _ => None,
        }
    };
    let resolver = ImageHrefResolver {
        resolve_data: ImageHrefResolver::default_data_resolver(),
        resolve_string: Box::new(find),
    };
    Options { image_href_resolver: resolver, ..Options::default() }
}

/// A drawing as a picture, without the letters its fonts are not here for.
fn drawn(book: &Book, path: &str) -> Option<DynamicImage> {
    use resvg::tiny_skia::{Pixmap, Transform};
    let mut options = drawing_options(book, path);
    options.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(&book.bytes(path)?, &options).ok()?;
    let size = tree.size();
    // A small one is drawn larger, or it would be seen as made of squares.
    let side = size.width().max(size.height());
    let scale = (1200.0 / side).clamp(f32::MIN_POSITIVE, 8.0);
    let [width, height] =
        [size.width(), size.height()].map(|side| ((side * scale).round() as u32).max(1));
    let mut drawn = Pixmap::new(width, height)?;
    drawn.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut drawn.as_mut());
    image::RgbaImage::from_raw(width, height, drawn.take()).map(DynamicImage::ImageRgba8)
}

/// What the user is choosing for the picture in sight.
#[derive(Default)]
pub struct Bench {
    /// The file it is of, and how large the picture is.
    path: String,
    size: [u32; 2],
    choice: Option<Choice>,
    /// Where the pointer began to choose a part, in the pixels of the picture.
    from: Option<Pos2>,
    /// The quality while it is being chosen.
    quality: Option<u8>,
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Part { x: u32, y: u32, width: u32, height: u32 },
    Size { width: u32, height: u32, keeps: bool },
}

impl Choice {
    fn step(self, [own_width, own_height]: [u32; 2]) -> Option<Step> {
        match self {
            Choice::Part { x, y, width, height } => {
                let is_part = [x, y, width, height] != [0, 0, own_width, own_height];
                is_part.then_some(Step::Crop { x, y, width, height })
            }
            Choice::Size { width, height, .. } => ([width, height] != [own_width, own_height])
                .then_some(Step::Resize { width, height }),
        }
    }
}

/// The side that goes with another when both change alike.
fn alike(new: u32, own: u32, other: u32) -> u32 {
    let side = f64::from(new) * f64::from(other) / f64::from(own.max(1));
    (side.round() as u32).clamp(1, LARGEST)
}

impl Bench {
    /// Shows the picture and what can be done to it.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        words: &Words,
        shown: &Shown,
        zoom: f32,
        (book, pictures, path): (&Book, &Pictures, &str),
    ) -> Option<Act> {
        // A menu can change the picture too, and what was chosen may be out of it.
        if self.path != path || self.size != shown.size {
            *self = Bench { path: path.into(), size: shown.size, ..Bench::default() };
        }
        let (can_undo, can_redo) = (pictures.can_undo(book, path), pictures.can_redo(book, path));
        let mut act = None;
        if ui.memory(|memory| memory.focused().is_none()) {
            let pressed = |modifiers, key| ui.input_mut(|it| it.consume_key(modifiers, key));
            if can_undo && pressed(Modifiers::COMMAND, Key::Z) {
                act = Some(Act::Undo);
            } else if can_redo && pressed(Modifiers::COMMAND, Key::Y) {
                act = Some(Act::Redo);
            }
        }
        let [width, height] = shown.size;
        ui.horizontal_wrapped(|ui| {
            for (label, face, it, can) in [
                ("Rotate Left", "⟲", Act::Do(Step::Left), true),
                ("Rotate Right", "⟳", Act::Do(Step::Right), true),
                ("Undo", "↩", Act::Undo, can_undo),
                ("Redo", "↪", Act::Redo, can_redo),
            ] {
                let label = words.get(label);
                let button = ui.add_enabled(can, Button::new(face)).on_hover_text(label);
                if button.accessible_name(label).clicked() {
                    act = Some(it);
                }
            }
            for (label, choice) in [
                ("Crop", Choice::Part { x: 0, y: 0, width, height }),
                ("Resize", Choice::Size { width, height, keeps: true }),
            ] {
                let is_it = self.choice.is_some_and(|present| {
                    std::mem::discriminant(&present) == std::mem::discriminant(&choice)
                });
                if ui.selectable_label(is_it, words.get(label)).clicked() {
                    self.choice = (!is_it).then_some(choice);
                }
            }
            if ui.button(words.get("Copy Image")).clicked() {
                act = Some(Act::Copy);
            }
            if shown.is_jpeg && can_undo {
                let present = pictures.quality(book, path);
                let mut quality = self.quality.unwrap_or(present);
                let label = words.get("Image Quality");
                ui.label(label);
                let slider = ui.add(Slider::new(&mut quality, 1..=100)).accessible_name(label);
                // Not at each step of the way, for the whole is written again.
                if slider.dragged() || slider.has_focus() {
                    self.quality = Some(quality);
                } else if let Some(chosen) = self.quality.take().or(Some(quality))
                    && chosen != present
                {
                    act = Some(Act::Quality(chosen));
                }
            }
            let size = RichText::new(format!("{width} × {height} ({})", told(zoom))).weak();
            ui.add(Label::new(size).extend());
        });
        if let Some(step) = self.ask(ui, words, shown.size) {
            act = Some(Act::Do(step));
        }
        self.draw(ui, shown, zoom, path);
        if act.is_some_and(|act| act != Act::Copy) {
            self.choice = None;
        }
        act
    }

    /// The numbers of what is being chosen, which can be typed too.
    fn ask(&mut self, ui: &mut Ui, words: &Words, own: [u32; 2]) -> Option<Step> {
        let choice = self.choice.as_mut()?;
        let (mut accepted, mut cancelled) = (false, false);
        let number = |ui: &mut Ui, label: &str, value: &mut u32, range| {
            let label = words.get(label);
            ui.label(label);
            let field = ui.add(DragValue::new(value).range(range).suffix(" px"));
            field.accessible_name(label).changed()
        };
        ui.horizontal_wrapped(|ui| {
            match choice {
                Choice::Part { x, y, width, height } => {
                    number(ui, "Left edge", x, 0..=own[0] - 1);
                    number(ui, "Top edge", y, 0..=own[1] - 1);
                    number(ui, "Width", width, 1..=own[0] - *x);
                    number(ui, "Height", height, 1..=own[1] - *y);
                    // The start may have gone past the end.
                    *width = (*width).min(own[0] - *x);
                    *height = (*height).min(own[1] - *y);
                }
                Choice::Size { width, height, keeps } => {
                    if number(ui, "Width", width, 1..=LARGEST) && *keeps {
                        *height = alike(*width, own[0], own[1]);
                    }
                    if number(ui, "Height", height, 1..=LARGEST) && *keeps {
                        *width = alike(*height, own[1], own[0]);
                    }
                    ui.add(Checkbox::new(keeps, words.get("Keep the proportions")));
                }
            }
            accepted = ui
                .add_enabled(choice.step(own).is_some(), Button::new(words.get("Apply")))
                .clicked();
            cancelled = ui.button(words.get("Cancel")).clicked();
        });
        if matches!(choice, Choice::Part { .. }) {
            ui.weak(words.get("Drag over the part of the image that is to stay."));
        }
        let step = choice.step(own).filter(|_| accepted);
        if cancelled {
            self.choice = None;
        }
        step
    }

    fn draw(&mut self, ui: &mut Ui, shown: &Shown, zoom: f32, path: &str) {
        let own = vec2(shown.size[0] as f32, shown.size[1] as f32);
        let room = ui.available_size() / own;
        // With no zoom it fits where it is.
        let scale = room.x.min(room.y).clamp(0.01, 1.0) * zoom;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                let is_part = matches!(self.choice, Some(Choice::Part { .. }));
                let sense = if is_part { Sense::drag() } else { Sense::hover() };
                let image = Image::new(&shown.texture).alt_text(path).sense(sense);
                let image = ui.add(image.fit_to_exact_size(own * scale));
                let Some(Choice::Part { x, y, width, height }) = &mut self.choice else { return };
                let start = image.rect.min;
                let to_own = |at: Pos2| {
                    let at = (at - start) / scale;
                    pos2(at.x.clamp(0.0, own.x), at.y.clamp(0.0, own.y))
                };
                if image.drag_started() {
                    self.from = ui.input(|input| input.pointer.press_origin()).map(to_own);
                }
                if let (Some(from), Some(to)) = (self.from, image.interact_pointer_pos()) {
                    let part = Rect::from_two_pos(from, to_own(to));
                    let [left, top] = [part.left().floor() as u32, part.top().floor() as u32];
                    (*x, *y) = (left.min(shown.size[0] - 1), top.min(shown.size[1] - 1));
                    *width = (part.right().ceil() as u32 - *x).clamp(1, shown.size[0] - *x);
                    *height = (part.bottom().ceil() as u32 - *y).clamp(1, shown.size[1] - *y);
                }
                if image.drag_stopped() {
                    self.from = None;
                }
                let corner = start + vec2(*x as f32, *y as f32) * scale;
                let part = Rect::from_min_size(corner, vec2(*width as f32, *height as f32) * scale);
                let painter = ui.painter();
                let shade = Color32::from_black_alpha(130);
                let all = image.rect;
                for rect in [
                    Rect::from_min_max(all.min, pos2(all.right(), part.top())),
                    Rect::from_min_max(pos2(all.left(), part.bottom()), all.max),
                    Rect::from_min_max(pos2(all.left(), part.top()), part.left_bottom()),
                    Rect::from_min_max(part.right_top(), pos2(all.right(), part.bottom())),
                ] {
                    painter.rect_filled(rect, 0.0, shade);
                }
                let stroke = Stroke::new(1.0, Color32::WHITE);
                painter.rect_stroke(part, 0.0, stroke, StrokeKind::Outside);
            });
        });
    }
}

impl Studio {
    /// Does something to the picture in sight.
    pub(crate) fn change_picture(&mut self, ctx: &Context, act: Act) {
        let Some(open) = &mut self.open else { return };
        let Some(path) = open.active_path().map(str::to_string) else { return };
        if open.book.kind(&path) != Kind::Image {
            return;
        }
        if act == Act::Copy {
            match read(&open.book.bytes(&path).unwrap_or_default()) {
                Ok((picture, _)) => {
                    ctx.copy_image(pixels(&picture));
                    self.say("Image copied.");
                }
                Err(reason) => self.question = Some(Question::Notice(reason)),
            }
            return;
        }
        let new = open.pictures.after(&open.book, &path, act);
        let done = match new {
            Ok(new) => {
                // It is undone where it is seen.
                let done = open.change_apart(ctx, &BTreeMap::new(), |book| {
                    book.replace(&path, new.to_vec());
                    Ok(())
                });
                self.status.clear();
                done.map(|_| ()).map_err(|refusal| self.refused(&refusal))
            }
            Err(reason) => Err(self.words.get(&reason).to_string()),
        };
        if let Err(reason) = done {
            self.question = Some(Question::Notice(reason));
        }
    }

    /// Whether what is in sight is a picture that has something to undo, and to
    /// do again.
    pub(crate) fn picture_history(&self) -> Option<(bool, bool)> {
        let open = self.open.as_ref()?;
        let path = open.active_path().filter(|path| open.book.kind(path) == Kind::Image)?;
        Some((open.pictures.can_undo(&open.book, path), open.pictures.can_redo(&open.book, path)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// Three by two: red, green and blue over black.
    fn sample() -> DynamicImage {
        let mut picture = RgbImage::new(3, 2);
        for (x, colour) in [[255, 0, 0], [0, 255, 0], [0, 0, 255]].into_iter().enumerate() {
            picture.put_pixel(x as u32, 0, Rgb(colour));
        }
        DynamicImage::ImageRgb8(picture)
    }

    fn data(format: ImageFormat) -> Vec<u8> {
        let mut data = Vec::new();
        sample().write_to(&mut Cursor::new(&mut data), format).unwrap();
        data
    }

    fn book(data: Vec<u8>) -> Book {
        Book::new([("a.png".to_string(), data)].into())
    }

    fn at(data: &[u8], x: u32, y: u32) -> [u8; 3] {
        read(data).unwrap().0.to_rgb8().get_pixel(x, y).0
    }

    #[test]
    fn a_picture_is_turned_and_cut_in_every_format_without_loss() {
        for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif] {
            let first = data(format);
            let left = changed(&first, &[Step::Left], 90).unwrap();
            assert_eq!(image::guess_format(&left).unwrap(), format);
            assert_eq!((at(&left, 0, 0), at(&left, 0, 2)), ([0, 0, 255], [255, 0, 0]));
            let right = changed(&first, &[Step::Right], 90).unwrap();
            assert_eq!((at(&right, 1, 0), at(&right, 0, 0)), ([255, 0, 0], [0, 0, 0]));
            let crop = Step::Crop { x: 1, y: 0, width: 2, height: 1 };
            let part = read(&changed(&first, &[crop], 90).unwrap()).unwrap().0;
            assert_eq!((part.width(), part.height()), (2, 1));
            assert_eq!(part.to_rgb8().get_pixel(0, 0).0, [0, 255, 0]);
            let size = Step::Resize { width: 6, height: 5 };
            let large = read(&changed(&first, &[size], 90).unwrap()).unwrap().0;
            assert_eq!((large.width(), large.height()), (6, 5));
        }
        let jpeg = changed(&data(ImageFormat::Jpeg), &[Step::Left], 90).unwrap();
        assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
    }

    #[test]
    fn what_is_undone_leaves_the_very_file_there_was() {
        let first = data(ImageFormat::Jpeg);
        let mut book = book(first.clone());
        let mut pictures = Pictures::default();
        let mut act = |book: &mut Book, act| {
            let new = pictures.after(book, "a.png", act).unwrap();
            book.replace("a.png", new.to_vec());
            (pictures.can_undo(book, "a.png"), pictures.can_redo(book, "a.png"))
        };
        assert_eq!(act(&mut book, Act::Do(Step::Left)), (true, false));
        let once = book.bytes("a.png").unwrap();
        assert_eq!(act(&mut book, Act::Do(Step::Left)), (true, false));
        assert_eq!(act(&mut book, Act::Undo), (true, true));
        assert_eq!(book.bytes("a.png").unwrap(), once);
        assert_eq!(act(&mut book, Act::Undo), (false, true));
        assert_eq!(*book.bytes("a.png").unwrap(), first[..]);
        assert_eq!(act(&mut book, Act::Redo), (true, true));
        assert_eq!(act(&mut book, Act::Do(Step::Right)), (true, false));
        // Another file in its place has nothing to undo.
        book.replace("a.png", data(ImageFormat::Png));
        assert!(!pictures.can_undo(&book, "a.png"));
    }

    #[test]
    fn a_worse_quality_takes_less_room() {
        let noise =
            |x: u32, y: u32| Rgb([((x * 37) ^ (y * 91)) as u8, (x * y) as u8, (y * 13) as u8]);
        let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 64, noise));
        let mut first = Vec::new();
        picture.write_to(&mut Cursor::new(&mut first), ImageFormat::Jpeg).unwrap();
        let of = |quality| changed(&first, &[Step::Left], quality).unwrap().len();
        assert!(of(20) < of(93));
    }

    #[test]
    fn a_moving_picture_and_what_is_none_are_refused() {
        use image::codecs::gif::GifEncoder;
        let mut data = Vec::new();
        let mut encoder = GifEncoder::new(&mut data);
        for _ in 0..2 {
            encoder.encode_frame(image::Frame::new(sample().to_rgba8())).unwrap();
        }
        drop(encoder);
        let refused = changed(&data, &[Step::Left], 90);
        assert_eq!(refused, Err("An animated image cannot be changed here.".into()));
        assert!(changed(b"nada", &[Step::Left], 90).is_err());
    }

    #[test]
    fn a_drawing_shows_the_pictures_of_the_book_and_no_others() {
        let outside = std::env::temp_dir().join(format!("studio-{}-fora.png", std::process::id()));
        std::fs::write(&outside, data(ImageFormat::Png)).unwrap();
        let svg = |link: &str| {
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'>\
                 <image href='{link}' width='30' height='20'/></svg>"
            )
        };
        let red = |link: &str| {
            let files = [
                ("I/a.svg".to_string(), svg(link).into_bytes()),
                ("a b.png".to_string(), data(ImageFormat::Png)),
            ];
            let drawn = drawn(&Book::new(files.into()), "I/a.svg").unwrap().to_rgb8();
            drawn.get_pixel(20, 20).0 == [255, 0, 0]
        };
        assert!(red("../a%20b.png"));
        assert!(!red(&outside.to_string_lossy().replace('\\', "/")));
        std::fs::remove_file(outside).unwrap();
    }

    #[test]
    fn the_other_side_goes_along() {
        assert_eq!((alike(50, 100, 60), alike(1, 100, 10), alike(9999, 1, 9)), (30, 1, LARGEST));
    }
}
