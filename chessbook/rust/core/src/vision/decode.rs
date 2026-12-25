//! Image files as greyscale pictures.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use super::array::Grey;
use super::raster::{luma, on_white};
use crate::error::{Error, Result};
use crate::pystr;

/// Pictures larger than this are taken for an attack and not opened.
const MOST_PIXELS: u64 = 178_956_970;

/// The formats a raster diagram might be stored in.
const FORMATS: [ImageFormat; 6] = [
    ImageFormat::Bmp,
    ImageFormat::Gif,
    ImageFormat::Jpeg,
    ImageFormat::Png,
    ImageFormat::Tiff,
    ImageFormat::WebP,
];

/// Reads a file, transparency showing the white page behind it.
pub fn open(path: &str) -> Result<Grey> {
    if path.contains('\0') {
        return Err(Error::value("embedded null character"));
    }
    let data = std::fs::read(path).map_err(|error| {
        let error = Error::from(error);
        let name = pystr::repr(path);
        let message = match error.kind {
            "FileNotFoundError" => format!("[Errno 2] No such file or directory: {name}"),
            "PermissionError" => format!("[Errno 13] Permission denied: {name}"),
            _ => error.message,
        };
        Error::new(error.kind, message)
    })?;
    decode(&data, path)
}

/// The picture in the bytes of the file called `name`.
pub fn decode(data: &[u8], name: &str) -> Result<Grey> {
    let format = image::guess_format(data).ok().filter(|format| FORMATS.contains(format));
    let unidentified = || {
        let message = format!("cannot identify image file {}", pystr::repr(name));
        Error::new("UnidentifiedImageError", message)
    };
    let mut reader = ImageReader::with_format(Cursor::new(data), format.ok_or_else(unidentified)?);
    reader.no_limits();
    let decoder = reader.into_decoder().map_err(|_| unidentified())?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels > MOST_PIXELS {
        return Err(Error::new(
            "DecompressionBombError",
            format!(
                "Image size ({pixels} pixels) exceeds limit of {MOST_PIXELS} pixels, \
                 could be decompression bomb DOS attack."
            ),
        ));
    }
    if format == Some(ImageFormat::Jpeg) && !is_whole_jpeg(data) {
        return Err(Error::new("OSError", "image file is truncated"));
    }
    let picture = DynamicImage::from_decoder(decoder)
        .map_err(|error| Error::new("OSError", format!("the image file is damaged: {error}")))?;
    Ok(Grey::from_bytes(height as usize, width as usize, &levels(picture)))
}

/// Whether a JPEG file goes on to its end mark. One cut short decodes all the
/// same, with grey where the rest of the board should be.
fn is_whole_jpeg(data: &[u8]) -> bool {
    const SCAN: u8 = 0xDA;
    let mut at = 2;
    while let Some(&[mark, kind, high, low]) = data.get(at..at + 4) {
        if mark != 0xFF {
            break;
        }
        if kind == SCAN {
            return data[at..].windows(2).any(|pair| pair == [0xFF, 0xD9]);
        }
        // Any number of fill bytes may stand before a mark.
        at += if kind == 0xFF { 1 } else { 2 + usize::from(u16::from_be_bytes([high, low])) };
    }
    true
}

/// One level of grey a pixel.
///
/// Deep colours lose their lower half, but deep greys are cut off at 255 as
/// Pillow cuts them, which leaves little of such a picture.
fn levels(picture: DynamicImage) -> Vec<u8> {
    let high = |level: u16| (level >> 8) as u8;
    match picture {
        DynamicImage::ImageLuma8(picture) => picture.into_raw(),
        DynamicImage::ImageLuma16(picture) => {
            picture.into_raw().into_iter().map(|level| level.min(255) as u8).collect()
        }
        DynamicImage::ImageRgb8(picture) => picture.pixels().map(|pixel| luma(pixel.0)).collect(),
        DynamicImage::ImageRgb16(picture) => {
            picture.pixels().map(|pixel| luma(pixel.0.map(high))).collect()
        }
        picture if picture.color().has_alpha() => {
            let deep = picture.color().bytes_per_pixel() / picture.color().channel_count() > 1;
            let pixels = if deep {
                picture.into_rgba16().into_raw().into_iter().map(high).collect()
            } else {
                picture.into_rgba8().into_raw()
            };
            on_white_paper(&pixels)
        }
        picture => picture.into_rgb8().pixels().map(|pixel| luma(pixel.0)).collect(),
    }
}

/// Four bytes a pixel, seen on white paper.
pub fn on_white_paper(pixels: &[u8]) -> Vec<u8> {
    pixels.as_chunks::<4>().0.iter().map(|&pixel| luma(on_white(pixel))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_picture_says_so() {
        let error = decode(b"not a picture", "a'b.png").unwrap_err();
        assert_eq!(error.message, "cannot identify image file \"a'b.png\"");
        let missing = open("/no/such/file.png").unwrap_err();
        assert_eq!(missing.message, "[Errno 2] No such file or directory: '/no/such/file.png'");
    }

    #[test]
    fn a_jpeg_cut_short_is_noticed() {
        let head = [0xFF, 0xD8, 0xFF, 0xFE, 0, 4, 0xFF, 0xD9, 0xFF, 0xDA, 0, 2, 7, 7];
        assert!(!is_whole_jpeg(&head));
        assert!(is_whole_jpeg(&[&head[..], &[0xFF, 0xD9]].concat()));
    }

    #[test]
    fn transparent_pixels_show_the_page() {
        assert_eq!(on_white_paper(&[0, 0, 0, 0, 0, 0, 0, 255, 9, 9, 9, 255]), [255, 0, 9]);
    }
}
