use std::io::Cursor;

use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use rand::{rngs::OsRng, RngCore};

use crate::wire::{InnerPayload, BITMAP_ACK, NONE, WEBP_CHUNK};

pub use crate::wire::CHUNK_BYTES;

pub fn prepare_image(encoded: &[u8], burn_seconds: u16) -> Result<Vec<InnerPayload>, &'static str> {
    if encoded.len() > 32 * 1024 * 1024 {
        return Err("Image input exceeds byte limit");
    }
    let mut reader = ImageReader::new(Cursor::new(encoded))
        .with_guessed_format()
        .map_err(|_| "Invalid image format")?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP | ImageFormat::Gif)
    ) {
        return Err("Unsupported image format");
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| "Invalid image")?;
    let orientation = decoder
        .orientation()
        .map_err(|_| "Invalid image orientation")?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "Image decode failed")?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > 720 {
        image = image.resize(720, 720, FilterType::Triangle);
    }
    let pixels = image.to_rgba8();
    let encoder = webp::Encoder::from_rgba(pixels.as_raw(), pixels.width(), pixels.height());
    let encoded = encoder
        .encode_simple(false, 50.0)
        .map_err(|_| "WebP encode failed")?;
    chunk_webp(&encoded, burn_seconds)
}

pub fn chunk_webp(webp: &[u8], burn_seconds: u16) -> Result<Vec<InnerPayload>, &'static str> {
    let total =
        u8::try_from(webp.len().div_ceil(CHUNK_BYTES)).map_err(|_| "Too many image chunks")?;
    if total == 0 {
        return Err("Empty image");
    }
    let mut group_id = vec![0; 8];
    OsRng.fill_bytes(&mut group_id);
    Ok(webp
        .chunks(CHUNK_BYTES)
        .enumerate()
        .map(|(index, data)| InnerPayload {
            content_type: WEBP_CHUNK,
            compression: NONE,
            burn_seconds,
            chunk_index: index as u8,
            chunk_total: total,
            group_id: group_id.clone(),
            data: data.to_vec(),
        })
        .collect())
}

pub fn missing_chunks(
    ack: &InnerPayload,
    expected_group: &[u8],
    expected_total: u8,
) -> Result<Vec<u8>, &'static str> {
    ack.validate()?;
    if ack.content_type != BITMAP_ACK
        || ack.group_id != expected_group
        || ack.chunk_total != expected_total
    {
        return Err("ACK does not match image");
    }
    Ok((0..ack.chunk_total)
        .filter(|index| ack.data[usize::from(*index) / 8] & (1 << (*index % 8)) == 0)
        .collect())
}

pub struct Reassembly {
    group: Vec<u8>,
    burn_seconds: u16,
    chunks: Vec<Option<Vec<u8>>>,
}

impl Reassembly {
    pub fn new(first: InnerPayload) -> Result<Self, &'static str> {
        let mut image = Self {
            group: first.group_id.clone(),
            burn_seconds: first.burn_seconds,
            chunks: vec![None; usize::from(first.chunk_total)],
        };
        image.insert(first)?;
        Ok(image)
    }

    pub fn insert(&mut self, chunk: InnerPayload) -> Result<(), &'static str> {
        chunk.validate()?;
        if chunk.content_type != WEBP_CHUNK
            || chunk.group_id != self.group
            || usize::from(chunk.chunk_total) != self.chunks.len()
            || chunk.burn_seconds != self.burn_seconds
        {
            return Err("Chunk does not match image");
        }
        let slot = &mut self.chunks[usize::from(chunk.chunk_index)];
        if let Some(previous) = slot {
            if previous != &chunk.data {
                return Err("Conflicting chunk");
            }
        } else {
            *slot = Some(chunk.data);
        }
        Ok(())
    }

    pub fn ack(&self) -> InnerPayload {
        let mut data = vec![0; self.chunks.len().div_ceil(8)];
        for (index, chunk) in self.chunks.iter().enumerate() {
            if chunk.is_some() {
                data[index / 8] |= 1 << (index % 8);
            }
        }
        InnerPayload {
            content_type: BITMAP_ACK,
            compression: NONE,
            burn_seconds: 0,
            chunk_index: 0,
            chunk_total: self.chunks.len() as u8,
            group_id: self.group.clone(),
            data,
        }
    }

    pub fn finish(&self) -> Option<Vec<u8>> {
        if self.chunks.iter().any(Option::is_none) {
            return None;
        }
        Some(self.chunks.iter().flatten().flatten().copied().collect())
    }
}
