pub const MAGIC_VERSION: [u8; 2] = [0x4d, 0x01];
pub const MAX_HOPS: u8 = 15;
pub const HEADER_LEN: usize = 83;
pub const TAG_LEN: usize = 16;
pub const INNER_HEADER_LEN: usize = 14;
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
pub const MAX_CIPHERTEXT_BYTES: usize = MAX_TEXT_BYTES + 512;
pub const MAX_FRAME_BYTES: usize = HEADER_LEN + MAX_CIPHERTEXT_BYTES;
pub const MAX_BATCH_BYTES: usize = 4 * 1024 * 1024;
pub const CHUNK_BYTES: usize = 2048;

pub const TEXT: u8 = 1;
pub const WEBP_CHUNK: u8 = 2;
pub const BITMAP_ACK: u8 = 3;
pub const NONE: u8 = 0;
pub const LZ4: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeshPacket {
    pub packet_id: [u8; 16],
    pub recipient_hint: [u8; 4],
    pub hop_count: u8,
    pub max_hops: u8,
    pub expires_at: u32,
    pub ephemeral_pub: [u8; 32],
    pub nonce: [u8; 24],
    pub ciphertext: Vec<u8>,
}

impl MeshPacket {
    fn header(&self, hops: u8) -> [u8; HEADER_LEN] {
        let mut header = [0; HEADER_LEN];
        header[..2].copy_from_slice(&MAGIC_VERSION);
        header[2..18].copy_from_slice(&self.packet_id);
        header[18..22].copy_from_slice(&self.recipient_hint);
        header[22] = (hops << 4) | self.max_hops;
        header[23..27].copy_from_slice(&self.expires_at.to_be_bytes());
        header[27..59].copy_from_slice(&self.ephemeral_pub);
        header[59..83].copy_from_slice(&self.nonce);
        header
    }

    // The current hop count can change in transit. The remaining header is authenticated.
    #[cfg(feature = "mobile")]
    pub(crate) fn aad(&self) -> [u8; HEADER_LEN] {
        self.header(0)
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.max_hops != MAX_HOPS || self.hop_count > self.max_hops {
            return Err("Invalid hop metadata");
        }
        if self.packet_id[6] >> 4 != 4 || self.packet_id[8] >> 6 != 2 {
            return Err("Invalid UUIDv4");
        }
        if !(TAG_LEN..=MAX_CIPHERTEXT_BYTES).contains(&self.ciphertext.len()) {
            return Err("Invalid ciphertext length");
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let mut bytes = self.header(self.hop_count).to_vec();
        bytes.extend_from_slice(&self.ciphertext);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if !(HEADER_LEN + TAG_LEN..=MAX_FRAME_BYTES).contains(&bytes.len())
            || bytes[..2] != MAGIC_VERSION
        {
            return Err("Invalid packet header or length");
        }
        let packet = Self {
            packet_id: bytes[2..18].try_into().unwrap(),
            recipient_hint: bytes[18..22].try_into().unwrap(),
            hop_count: bytes[22] >> 4,
            max_hops: bytes[22] & 15,
            expires_at: u32::from_be_bytes(bytes[23..27].try_into().unwrap()),
            ephemeral_pub: bytes[27..59].try_into().unwrap(),
            nonce: bytes[59..83].try_into().unwrap(),
            ciphertext: bytes[83..].to_vec(),
        };
        packet.validate()?;
        Ok(packet)
    }

    pub fn expired(&self, now: u32) -> bool {
        self.expires_at <= now
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "mobile", derive(uniffi::Record))]
pub struct InnerPayload {
    pub content_type: u8,
    pub compression: u8,
    pub burn_seconds: u16,
    pub chunk_index: u8,
    pub chunk_total: u8,
    pub group_id: Vec<u8>,
    pub data: Vec<u8>,
}

impl InnerPayload {
    pub fn text(text: &str, burn_seconds: u16) -> Result<Self, &'static str> {
        if text.len() > MAX_TEXT_BYTES {
            return Err("Text exceeds byte limit");
        }
        let (compression, data) = if text.len() < 120 {
            (NONE, text.as_bytes().to_vec())
        } else {
            (LZ4, lz4_flex::compress_prepend_size(text.as_bytes()))
        };
        Ok(Self {
            content_type: TEXT,
            compression,
            burn_seconds,
            chunk_index: 0,
            chunk_total: 1,
            group_id: vec![0; 8],
            data,
        })
    }

    pub fn decode_text(&self) -> Result<String, &'static str> {
        if self.content_type != TEXT {
            return Err("Expected text payload");
        }
        if self.compression == NONE {
            if self.data.len() > MAX_TEXT_BYTES {
                return Err("Text exceeds byte limit");
            }
            return String::from_utf8(self.data.clone()).map_err(|_| "Invalid UTF-8");
        }
        let size = self.lz4_size()?;
        let mut decoded = vec![0; size];
        let actual = lz4_flex::decompress_into(&self.data[4..], &mut decoded)
            .map_err(|_| "Invalid LZ4 block")?;
        if actual != size {
            return Err("Invalid LZ4 length");
        }
        String::from_utf8(decoded).map_err(|_| "Invalid UTF-8")
    }

    fn lz4_size(&self) -> Result<usize, &'static str> {
        if self.compression != LZ4 || self.data.len() < 4 {
            return Err("Invalid compression header");
        }
        let size = u32::from_le_bytes(self.data[..4].try_into().unwrap()) as usize;
        if size > MAX_TEXT_BYTES {
            return Err("LZ4 output exceeds byte limit");
        }
        Ok(size)
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.group_id.len() != 8
            || self.data.len() > MAX_CIPHERTEXT_BYTES - INNER_HEADER_LEN - TAG_LEN
        {
            return Err("Invalid payload length");
        }
        match self.content_type {
            TEXT if self.chunk_index == 0 && self.chunk_total == 1 => {
                self.decode_text()?;
            }
            WEBP_CHUNK
                if self.compression == NONE
                    && self.chunk_index < self.chunk_total
                    && (1..=CHUNK_BYTES).contains(&self.data.len())
                    && (self.chunk_index == self.chunk_total - 1
                        || self.data.len() == CHUNK_BYTES) => {}
            BITMAP_ACK
                if self.compression == NONE
                    && self.burn_seconds == 0
                    && self.chunk_index == 0
                    && valid_bitmap(self.chunk_total, &self.data) => {}
            _ => return Err("Invalid payload metadata"),
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let mut bytes = Vec::with_capacity(INNER_HEADER_LEN + self.data.len());
        bytes.extend([self.content_type, self.compression]);
        bytes.extend(self.burn_seconds.to_be_bytes());
        bytes.extend([self.chunk_index, self.chunk_total]);
        bytes.extend_from_slice(&self.group_id);
        bytes.extend_from_slice(&self.data);
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if !(INNER_HEADER_LEN..=MAX_CIPHERTEXT_BYTES - TAG_LEN).contains(&bytes.len()) {
            return Err("Invalid inner payload length");
        }
        let payload = Self {
            content_type: bytes[0],
            compression: bytes[1],
            burn_seconds: u16::from_be_bytes(bytes[2..4].try_into().unwrap()),
            chunk_index: bytes[4],
            chunk_total: bytes[5],
            group_id: bytes[6..14].to_vec(),
            data: bytes[14..].to_vec(),
        };
        payload.validate()?;
        Ok(payload)
    }
}

fn valid_bitmap(total: u8, bitmap: &[u8]) -> bool {
    total != 0
        && bitmap.len() == usize::from(total).div_ceil(8)
        && (total.is_multiple_of(8) || bitmap[bitmap.len() - 1] >> (total % 8) == 0)
}

pub fn encode_batch(packets: &[MeshPacket]) -> Result<Vec<u8>, &'static str> {
    let mut sorted: Vec<_> = packets.iter().collect();
    sorted.sort_by_key(|packet| packet.ciphertext.len());
    let mut batch = Vec::new();
    for packet in sorted {
        let bytes = packet.encode()?;
        if batch.len() + 4 + bytes.len() > MAX_BATCH_BYTES {
            return Err("Batch exceeds byte limit");
        }
        batch.extend((bytes.len() as u32).to_be_bytes());
        batch.extend(bytes);
    }
    Ok(batch)
}

pub fn decode_batch(mut bytes: &[u8]) -> Result<Vec<MeshPacket>, &'static str> {
    if bytes.len() > MAX_BATCH_BYTES {
        return Err("Batch exceeds byte limit");
    }
    let mut packets = Vec::new();
    while !bytes.is_empty() {
        let (length, rest) = bytes.split_at_checked(4).ok_or("Truncated frame length")?;
        let length = u32::from_be_bytes(length.try_into().unwrap()) as usize;
        let (frame, remaining) = rest.split_at_checked(length).ok_or("Truncated frame")?;
        packets.push(MeshPacket::decode(frame)?);
        bytes = remaining;
    }
    Ok(packets)
}
