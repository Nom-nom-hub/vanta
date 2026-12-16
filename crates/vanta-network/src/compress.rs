//! First-party bounded gzip, zlib, and raw DEFLATE decoding (RFC 1950–1952).

use crate::error::NetworkError;

const MAX_BITS: usize = 15;

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// Computes the standard CRC-32 used by gzip.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let index = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = CRC_TABLE[index] ^ (crc >> 8);
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

fn corrupt(message: impl Into<String>) -> NetworkError {
    NetworkError::Decompression {
        message: message.into(),
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buffer: u64,
    bits: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buffer: 0,
            bits: 0,
        }
    }

    fn ensure(&mut self, count: u8) -> Result<(), NetworkError> {
        while self.bits < count {
            if self.pos >= self.data.len() {
                return Err(corrupt("unexpected end of compressed stream"));
            }
            self.buffer |= u64::from(self.data[self.pos]) << self.bits;
            self.pos += 1;
            self.bits += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, count: u8) -> Result<u32, NetworkError> {
        if count == 0 {
            return Ok(0);
        }
        self.ensure(count)?;
        let mask = (1u64 << count) - 1;
        let value = (self.buffer & mask) as u32;
        self.buffer >>= count;
        self.bits -= count;
        Ok(value)
    }

    fn read_bit(&mut self) -> Result<u32, NetworkError> {
        self.read_bits(1)
    }

    fn align_byte(&mut self) {
        let drop = self.bits % 8;
        self.buffer >>= drop;
        self.bits -= drop;
    }

    fn read_aligned_u16(&mut self) -> Result<u16, NetworkError> {
        let low = self.read_aligned_byte()?;
        let high = self.read_aligned_byte()?;
        Ok(u16::from(low) | (u16::from(high) << 8))
    }

    fn read_aligned_byte(&mut self) -> Result<u8, NetworkError> {
        self.ensure(8)?;
        let byte = (self.buffer & 0xFF) as u8;
        self.buffer >>= 8;
        self.bits -= 8;
        Ok(byte)
    }

    fn consumed(&self) -> usize {
        self.pos - usize::from(self.bits / 8)
    }

    fn copy_remaining_bytes(
        &mut self,
        output: &mut Vec<u8>,
        count: usize,
        max: usize,
    ) -> Result<(), NetworkError> {
        if output.len() + count > max {
            return Err(NetworkError::BodyLimit {
                limit: max,
                stage: "decoded",
            });
        }
        for _ in 0..count {
            if self.bits >= 8 {
                output.push((self.buffer & 0xFF) as u8);
                self.buffer >>= 8;
                self.bits -= 8;
            } else {
                // Byte alignment guarantees no partial bits remain here.
                if self.pos >= self.data.len() {
                    return Err(corrupt("truncated stored block"));
                }
                output.push(self.data[self.pos]);
                self.pos += 1;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Huffman {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, NetworkError> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &length in lengths {
            if usize::from(length) > MAX_BITS {
                return Err(corrupt("Huffman code length exceeds 15"));
            }
            if length > 0 {
                counts[usize::from(length)] += 1;
            }
        }
        let mut left: i32 = 1;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(corrupt("oversubscribed Huffman code"));
            }
        }
        let mut offsets = [0usize; MAX_BITS + 1];
        let mut total = 0usize;
        for len in 1..=MAX_BITS {
            offsets[len] = total;
            total += usize::from(counts[len]);
        }
        let mut symbols = vec![0u16; total];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length > 0 {
                let len = usize::from(length);
                let slot = &mut offsets[len];
                symbols[*slot] = symbol as u16;
                *slot += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, NetworkError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=MAX_BITS {
            code |= reader.read_bit()? as i32;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                let offset = (code - first) as usize;
                return self
                    .symbols
                    .get(index + offset)
                    .copied()
                    .ok_or_else(|| corrupt("invalid Huffman code"));
            }
            index += usize::from(self.counts[len]);
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(corrupt("invalid Huffman code"))
    }
}

fn fixed_tables() -> Result<(Huffman, Huffman), NetworkError> {
    let mut lit_lengths = [0u8; 288];
    for (symbol, length) in lit_lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_lengths = [5u8; 32];
    Ok((
        Huffman::from_lengths(&lit_lengths)?,
        Huffman::from_lengths(&dist_lengths)?,
    ))
}

fn dynamic_tables(reader: &mut BitReader<'_>) -> Result<(Huffman, Huffman), NetworkError> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(corrupt("invalid dynamic Huffman header"));
    }
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let mut code_lengths = [0u8; 19];
    for &slot in ORDER.iter().take(hclen) {
        code_lengths[slot] = reader.read_bits(3)? as u8;
    }
    let code_table = Huffman::from_lengths(&code_lengths)?;
    let mut lengths = vec![0u8; hlit + hdist];
    let mut index = 0usize;
    while index < lengths.len() {
        let symbol = code_table.decode(reader)?;
        match symbol {
            0..=15 => {
                lengths[index] = symbol as u8;
                index += 1;
            }
            16 => {
                if index == 0 {
                    return Err(corrupt("repeat code with no previous length"));
                }
                let previous = lengths[index - 1];
                let repeat = reader.read_bits(2)? as usize + 3;
                if index + repeat > lengths.len() {
                    return Err(corrupt("code length repeat exceeds table"));
                }
                for slot in &mut lengths[index..index + repeat] {
                    *slot = previous;
                }
                index += repeat;
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                if index + repeat > lengths.len() {
                    return Err(corrupt("zero repeat exceeds table"));
                }
                index += repeat;
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                if index + repeat > lengths.len() {
                    return Err(corrupt("long zero repeat exceeds table"));
                }
                index += repeat;
            }
            _ => return Err(corrupt("invalid code-length symbol")),
        }
    }
    if lengths[256] == 0 {
        return Err(corrupt("dynamic block has no end-of-block symbol"));
    }
    let lit = Huffman::from_lengths(&lengths[..hlit])?;
    let dist = Huffman::from_lengths(&lengths[hlit..])?;
    Ok((lit, dist))
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct InflateResult {
    output: Vec<u8>,
    consumed: usize,
}

fn inflate_internal(data: &[u8], max_output: usize) -> Result<InflateResult, NetworkError> {
    let mut reader = BitReader::new(data);
    let mut output = Vec::new();
    let mut final_block = false;
    while !final_block {
        final_block = reader.read_bit()? != 0;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_byte();
                let length = reader.read_aligned_u16()?;
                let complement = reader.read_aligned_u16()?;
                if length != !complement {
                    return Err(corrupt("stored block length complement mismatch"));
                }
                reader.copy_remaining_bytes(&mut output, usize::from(length), max_output)?;
            }
            1 | 2 => {
                let (lit_table, dist_table) = if block_type == 1 {
                    fixed_tables()?
                } else {
                    dynamic_tables(&mut reader)?
                };
                loop {
                    let symbol = lit_table.decode(&mut reader)?;
                    match symbol {
                        0..=255 => {
                            if output.len() >= max_output {
                                return Err(NetworkError::BodyLimit {
                                    limit: max_output,
                                    stage: "decoded",
                                });
                            }
                            output.push(symbol as u8);
                        }
                        256 => break,
                        257..=285 => {
                            let index = usize::from(symbol - 257);
                            let extra = u32::from(LENGTH_EXTRA[index]);
                            let length_base = u32::from(LENGTH_BASE[index]);
                            let length = (length_base + reader.read_bits(extra as u8)?) as usize;
                            let dist_symbol = dist_table.decode(&mut reader)?;
                            if dist_symbol >= 30 {
                                return Err(corrupt("invalid distance code"));
                            }
                            let d_index = usize::from(dist_symbol);
                            let extra = u32::from(DIST_EXTRA[d_index]);
                            let base = u32::from(DIST_BASE[d_index]);
                            let distance = (base + reader.read_bits(extra as u8)?) as usize;
                            if distance == 0 || distance > output.len() {
                                return Err(corrupt("distance exceeds output history"));
                            }
                            if output.len() + length > max_output {
                                return Err(NetworkError::BodyLimit {
                                    limit: max_output,
                                    stage: "decoded",
                                });
                            }
                            for _ in 0..length {
                                let byte = output[output.len() - distance];
                                output.push(byte);
                            }
                        }
                        _ => return Err(corrupt("invalid literal/length symbol")),
                    }
                }
            }
            _ => return Err(corrupt("invalid DEFLATE block type 3")),
        }
    }
    reader.align_byte();
    let consumed = reader.consumed();
    Ok(InflateResult { output, consumed })
}

/// Inflates a raw DEFLATE stream with an output byte cap.
///
/// # Errors
/// Returns `Decompression` for malformed input or `BodyLimit` when the output
/// exceeds `max_output`.
pub fn inflate_raw(data: &[u8], max_output: usize) -> Result<Vec<u8>, NetworkError> {
    let result = inflate_internal(data, max_output)?;
    if result.consumed != data.len() {
        return Err(corrupt("trailing bytes after DEFLATE stream"));
    }
    Ok(result.output)
}

/// Decodes a zlib-wrapped DEFLATE stream and verifies its Adler-32 checksum.
///
/// # Errors
/// Returns `Decompression` for malformed input or `BodyLimit` when the output
/// exceeds `max_output`.
pub fn zlib_decompress(data: &[u8], max_output: usize) -> Result<Vec<u8>, NetworkError> {
    if data.len() < 6 {
        return Err(corrupt("zlib stream is too short"));
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0F != 8 || cmf >> 4 > 7 {
        return Err(corrupt("invalid zlib compression method/window"));
    }
    if (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err(corrupt("invalid zlib header checksum"));
    }
    if flg & 0x20 != 0 {
        return Err(corrupt("zlib preset dictionary is not supported"));
    }
    let result = inflate_internal(&data[2..], max_output)?;
    let trailer_start = 2 + result.consumed;
    if trailer_start + 4 > data.len() {
        return Err(corrupt("truncated zlib Adler-32 trailer"));
    }
    if trailer_start + 4 != data.len() {
        return Err(corrupt("trailing bytes after zlib stream"));
    }
    let expected = u32::from_be_bytes([
        data[trailer_start],
        data[trailer_start + 1],
        data[trailer_start + 2],
        data[trailer_start + 3],
    ]);
    if adler32(&result.output) != expected {
        return Err(corrupt("zlib Adler-32 mismatch"));
    }
    Ok(result.output)
}

/// Decodes an HTTP `Content-Encoding: deflate` body.
///
/// A valid zlib wrapper is required when its header is present; otherwise a
/// raw DEFLATE stream is accepted for interoperability with older servers.
///
/// # Errors
/// Returns `Decompression` for malformed input or `BodyLimit` on oversize.
pub fn inflate_deflate_body(data: &[u8], max_output: usize) -> Result<Vec<u8>, NetworkError> {
    let zlib_header_candidate = data.len() >= 2
        && data[0] & 0x0F == 8
        && data[0] >> 4 <= 7
        && !(data[1] & 0x20 != 0)
        && (u16::from(data[0]) * 256 + u16::from(data[1])) % 31 == 0;
    if zlib_header_candidate {
        zlib_decompress(data, max_output)
    } else {
        inflate_raw(data, max_output)
    }
}

/// Decodes a gzip stream and verifies CRC-32 and ISIZE.
///
/// # Errors
/// Returns `Decompression` for malformed input or `BodyLimit` when the output
/// exceeds `max_output`.
pub fn gunzip(data: &[u8], max_output: usize) -> Result<Vec<u8>, NetworkError> {
    if data.len() < 18 {
        return Err(corrupt("gzip stream is too short"));
    }
    if data[0] != 0x1f || data[1] != 0x8b {
        return Err(corrupt("invalid gzip magic"));
    }
    if data[2] != 8 {
        return Err(corrupt("unsupported gzip compression method"));
    }
    let flags = data[3];
    if flags & 0xE0 != 0 {
        return Err(corrupt("reserved gzip header flags are set"));
    }
    let mut offset = 10usize;
    if flags & 0x04 != 0 {
        if offset + 2 > data.len() {
            return Err(corrupt("truncated gzip extra field length"));
        }
        let extra_len = usize::from(u16::from_le_bytes([data[offset], data[offset + 1]]));
        offset += 2;
        if offset + extra_len > data.len() {
            return Err(corrupt("truncated gzip extra field"));
        }
        offset += extra_len;
    }
    for flag in [0x08u8, 0x10u8] {
        if flags & flag != 0 {
            let Some(relative) = data[offset..].iter().position(|&b| b == 0) else {
                return Err(corrupt("unterminated gzip header string"));
            };
            offset += relative + 1;
        }
    }
    if flags & 0x02 != 0 {
        if offset + 2 > data.len() {
            return Err(corrupt("truncated gzip header CRC"));
        }
        let expected_header_crc = u16::from_le_bytes([data[offset], data[offset + 1]]);
        let actual_header_crc = (crc32(&data[..offset]) & 0xFFFF) as u16;
        if expected_header_crc != actual_header_crc {
            return Err(corrupt("gzip header CRC mismatch"));
        }
        offset += 2;
    }
    let result = inflate_internal(&data[offset..], max_output)?;
    let trailer_start = offset + result.consumed;
    if trailer_start + 8 > data.len() {
        return Err(corrupt("truncated gzip trailer"));
    }
    if trailer_start + 8 != data.len() {
        return Err(corrupt("trailing bytes after gzip stream"));
    }
    let expected_crc = u32::from_le_bytes([
        data[trailer_start],
        data[trailer_start + 1],
        data[trailer_start + 2],
        data[trailer_start + 3],
    ]);
    let expected_size = u32::from_le_bytes([
        data[trailer_start + 4],
        data[trailer_start + 5],
        data[trailer_start + 6],
        data[trailer_start + 7],
    ]);
    if crc32(&result.output) != expected_crc {
        return Err(corrupt("gzip CRC-32 mismatch"));
    }
    if expected_size != (result.output.len() as u32) {
        return Err(corrupt("gzip ISIZE mismatch"));
    }
    Ok(result.output)
}
