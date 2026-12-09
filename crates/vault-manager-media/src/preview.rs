#![forbid(unsafe_code)]

use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::sync::Arc;

use encoding_rs::{Encoding, GB18030, UTF_8, UTF_16BE, UTF_16LE};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageFormat, ImageReader, Limits};
use vault_security::{Result, VaultError};
use zeroize::Zeroizing;

use crate::reader::VaultReader;

pub const MAX_TEXT_PREVIEW_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;
pub const MAX_IMAGE_DECODE_BYTES: u64 = 512 * 1024 * 1024;
pub const THUMBNAIL_MAX_EDGE: u32 = 320;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Gb18030,
}

impl TextEncoding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Gb18030 => "gb18030",
        }
    }

    fn encoding(self) -> &'static Encoding {
        match self {
            Self::Utf8 => UTF_8,
            Self::Utf16Le => UTF_16LE,
            Self::Utf16Be => UTF_16BE,
            Self::Gb18030 => GB18030,
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct TextPreview {
    pub text: Zeroizing<String>,
    pub encoding: TextEncoding,
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
}

pub struct GeneratedThumbnail {
    pub jpeg: Zeroizing<Vec<u8>>,
    pub width: u16,
    pub height: u16,
}

pub struct VaultReaderSource {
    reader: Arc<VaultReader>,
    offset: u64,
}

impl VaultReaderSource {
    pub fn new(reader: Arc<VaultReader>) -> Self {
        Self { reader, offset: 0 }
    }
}

impl Read for VaultReaderSource {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let remaining = self.reader.plaintext_size().saturating_sub(self.offset);
        let count = remaining.min(buffer.len() as u64) as usize;
        if count == 0 {
            return Ok(0);
        }
        let read = self
            .reader
            .read_at(self.offset, &mut buffer[..count])
            .map_err(map_reader_error)?;
        self.offset += read as u64;
        Ok(read)
    }
}

impl Seek for VaultReaderSource {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        let next = match position {
            SeekFrom::Start(value) => i128::from(value),
            SeekFrom::Current(value) => i128::from(self.offset) + i128::from(value),
            SeekFrom::End(value) => i128::from(self.reader.plaintext_size()) + i128::from(value),
        };
        if next < 0 || next > i128::from(u64::MAX) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid preview seek",
            ));
        }
        self.offset = next as u64;
        Ok(self.offset)
    }
}

pub fn read_text_preview(
    reader: &Arc<VaultReader>,
    encoding: Option<TextEncoding>,
) -> Result<TextPreview> {
    let size = reader.plaintext_size();
    let length = size.min(MAX_TEXT_PREVIEW_BYTES);
    let bytes = reader.read_range(0, length)?;
    let (selected, had_errors, decoded) = match encoding {
        Some(selected) => {
            let (decoded, _, had_errors) = selected.encoding().decode(&bytes);
            (selected, had_errors, decoded)
        }
        None => {
            if let Some((encoding, bom_len)) = Encoding::for_bom(&bytes) {
                let selected = if encoding == UTF_8 {
                    TextEncoding::Utf8
                } else if encoding == UTF_16LE {
                    TextEncoding::Utf16Le
                } else if encoding == UTF_16BE {
                    TextEncoding::Utf16Be
                } else {
                    TextEncoding::Gb18030
                };
                let (decoded, had_errors) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
                (selected, had_errors, decoded)
            } else if std::str::from_utf8(&bytes).is_ok() {
                (TextEncoding::Utf8, false, UTF_8.decode(&bytes).0)
            } else {
                let (decoded, _, had_errors) = GB18030.decode(&bytes);
                (TextEncoding::Gb18030, had_errors, decoded)
            }
        }
    };
    if encoding.is_none() && looks_binary(&decoded, had_errors) {
        return Err(VaultError::ManagerUnsupported);
    }
    Ok(TextPreview {
        text: Zeroizing::new(decoded.into_owned()),
        encoding: selected,
        truncated: size > MAX_TEXT_PREVIEW_BYTES,
    })
}

pub fn inspect_image(reader: &Arc<VaultReader>) -> Result<ImageInfo> {
    let source = VaultReaderSource::new(Arc::clone(reader));
    let image = image_reader(source)?;
    validate_format(image.format())?;
    let dimensions = image.into_dimensions().map_err(map_image_error)?;
    validate_dimensions(dimensions.0, dimensions.1)?;
    Ok(ImageInfo {
        width: dimensions.0,
        height: dimensions.1,
    })
}

pub fn generate_image_thumbnail(reader: &Arc<VaultReader>) -> Result<GeneratedThumbnail> {
    let source = VaultReaderSource::new(Arc::clone(reader));
    let image = image_reader(source)?;
    validate_format(image.format())?;
    let dimensions = image.into_dimensions().map_err(map_image_error)?;
    validate_dimensions(dimensions.0, dimensions.1)?;

    let source = VaultReaderSource::new(Arc::clone(reader));
    let image = image_reader(source)?.decode().map_err(map_image_error)?;
    let scale = THUMBNAIL_MAX_EDGE as f64 / dimensions.0.max(dimensions.1) as f64;
    let width = ((dimensions.0 as f64 * scale).round() as u32).max(1);
    let height = ((dimensions.1 as f64 * scale).round() as u32).max(1);
    let resized: DynamicImage = image.resize_exact(width, height, FilterType::Triangle);
    let rgb = resized.to_rgb8();
    let mut cursor = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut cursor, 85)
        .encode(rgb.as_raw(), width, height, ExtendedColorType::Rgb8)
        .map_err(map_image_error)?;
    let jpeg = Zeroizing::new(cursor.into_inner());
    if jpeg.is_empty() || jpeg.len() as u64 > 1024 * 1024 {
        return Err(VaultError::ManagerLimit);
    }
    Ok(GeneratedThumbnail {
        jpeg,
        width: u16::try_from(width).map_err(|_| VaultError::ManagerLimit)?,
        height: u16::try_from(height).map_err(|_| VaultError::ManagerLimit)?,
    })
}

fn image_reader<R: Read + Seek>(source: R) -> std::io::Result<ImageReader<BufReader<R>>> {
    let mut reader = ImageReader::new(BufReader::new(source)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_PIXELS as u32);
    limits.max_image_height = Some(MAX_IMAGE_PIXELS as u32);
    limits.max_alloc = Some(MAX_IMAGE_DECODE_BYTES);
    reader.limits(limits);
    Ok(reader)
}

fn validate_format(format: Option<ImageFormat>) -> Result<()> {
    match format {
        Some(
            ImageFormat::Jpeg
            | ImageFormat::Png
            | ImageFormat::WebP
            | ImageFormat::Gif
            | ImageFormat::Bmp,
        ) => Ok(()),
        _ => Err(VaultError::ManagerUnsupported),
    }
}

fn validate_dimensions(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(VaultError::ManagerUnsupported);
    }
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(VaultError::ManagerLimit)?;
    if pixels > MAX_IMAGE_PIXELS
        || pixels.checked_mul(4).ok_or(VaultError::ManagerLimit)? > MAX_IMAGE_DECODE_BYTES
    {
        return Err(VaultError::ManagerLimit);
    }
    Ok(())
}

fn looks_binary(text: &str, had_errors: bool) -> bool {
    let chars = text.chars().count();
    if chars == 0 {
        return false;
    }
    let controls = text
        .chars()
        .filter(|value| value.is_control() && !matches!(value, '\n' | '\r' | '\t'))
        .count();
    let replacements = text.matches('\u{fffd}').count();
    controls.saturating_mul(50) > chars || (had_errors && replacements.saturating_mul(100) > chars)
}

fn map_reader_error(error: VaultError) -> std::io::Error {
    let kind = if matches!(error, VaultError::ManagerSessionExpired) {
        std::io::ErrorKind::PermissionDenied
    } else {
        std::io::ErrorKind::Other
    };
    std::io::Error::new(kind, error.to_string())
}

fn map_image_error(error: image::ImageError) -> VaultError {
    match error {
        image::ImageError::Limits(_) => VaultError::ManagerLimit,
        _ => VaultError::ManagerUnsupported,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::io::Cursor;

    use image::ImageEncoder;
    use vault_manager_store::{VaultStore, create_vault};

    use super::*;
    use crate::{BlockCache, write_vault_object};

    struct Fixture {
        reader: Arc<VaultReader>,
        _temp: vault_manager_testkit::fixture::TestDir,
    }

    fn fixture(bytes: Vec<u8>) -> Fixture {
        let temp = vault_manager_testkit::fixture::TestDir::new().unwrap();
        let layout = create_vault(temp.path(), "Preview", |_| {
            Ok((b"header".to_vec(), b"manifest".to_vec()))
        })
        .unwrap();
        let store = VaultStore::open(layout.root()).unwrap();
        let vmk = [0x11; 32];
        let object_id = "33333333333333333333333333333333";
        write_vault_object(
            &store,
            &vmk,
            [0x22; 16],
            object_id,
            1024 * 1024,
            bytes.len() as u64,
            Cursor::new(bytes),
        )
        .unwrap();
        let reader = Arc::new(
            VaultReader::open(
                &store,
                &vmk,
                object_id,
                Arc::new(BlockCache::new(256 * 1024 * 1024, 4)),
            )
            .unwrap(),
        );
        Fixture {
            reader,
            _temp: temp,
        }
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                vec![0x80; width as usize * height as usize * 4].as_slice(),
                width,
                height,
                ExtendedColorType::Rgba8,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn text_auto_detects_utf8_utf16_and_gb18030() {
        let mut utf16 = vec![0xff, 0xfe];
        for unit in "hello 世界".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let cases = [
            (TextEncoding::Utf8, "hello 世界".as_bytes().to_vec()),
            (TextEncoding::Utf16Le, utf16),
            (TextEncoding::Gb18030, [0xd6, 0xd0, 0xce, 0xc4].to_vec()),
        ];
        for (expected, bytes) in cases {
            let fixture = fixture(bytes);
            let preview = read_text_preview(&fixture.reader, None).unwrap();
            assert_eq!(preview.encoding, expected);
            assert!(!preview.truncated);
        }
    }

    #[test]
    fn text_manual_override_and_binary_rejection() {
        let text_fixture = fixture([0xd6, 0xd0, 0xce, 0xc4].to_vec());
        let preview = read_text_preview(&text_fixture.reader, Some(TextEncoding::Gb18030)).unwrap();
        assert_eq!(&*preview.text, "中文");
        let binary = fixture(vec![0; 64]);
        assert!(read_text_preview(&binary.reader, None).is_err());
        assert!(read_text_preview(&binary.reader, Some(TextEncoding::Utf8)).is_ok());
    }

    #[test]
    fn text_preview_truncates_at_limit() {
        let fixture = fixture(vec![b'a'; MAX_TEXT_PREVIEW_BYTES as usize + 1]);
        let preview = read_text_preview(&fixture.reader, None).unwrap();
        assert!(preview.truncated);
        assert_eq!(preview.text.len(), MAX_TEXT_PREVIEW_BYTES as usize);
    }

    #[test]
    fn image_thumbnail_is_bounded_and_decodable() {
        let fixture = fixture(png(640, 480));
        let info = inspect_image(&fixture.reader).unwrap();
        assert_eq!((info.width, info.height), (640, 480));
        let thumbnail = generate_image_thumbnail(&fixture.reader).unwrap();
        assert_eq!((thumbnail.width, thumbnail.height), (320, 240));
        let decoded = image::load_from_memory(&thumbnail.jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (320, 240));
    }
}
