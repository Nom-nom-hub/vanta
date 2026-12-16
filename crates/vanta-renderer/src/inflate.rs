//! Bounded DEFLATE (RFC 1951) and zlib (RFC 1950) decompressor used by the
//! in-house PNG decoder.
//!
//! The decompressor is written for untrusted input: every length/distance is
//! validated, back-references cannot exceed the produced output, and the
//! output buffer is capped by the caller before allocation.

const MAX_BITS: usize = 15;
const WINDOW_SIZE: usize = 32_768;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InflateError {
    Truncated,
    InvalidZlibHeader,
    PresetDictionaryUnsupported,
    InvalidBlockType,
    InvalidStoredBlock,
    InvalidHuffmanTable,
    InvalidSymbol,
    InvalidDistance,
    OutputTooLarge,
    AdlerMismatch,
    TrailingData,
}

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn fallible_read_bit(&mut self) -> Result<u32, InflateError> {
        if self.bit_count == 0 {
            let byte = *self
                .data
                .get(self.byte_pos)
                .ok_or(InflateError::Truncated)?;
            self.byte_pos += 1;
            self.bit_buf = u32::from(byte);
            self.bit_count = 8;
        }
        let bit = self.bit_buf & 1;
        self.bit_buf >>= 1;
        self.bit_count -= 1;
        Ok(bit)
    }

    fn read_bits(&mut self, count: u32) -> Result<u32, InflateError> {
        let mut value = 0u32;
        for shift in 0..count {
            value |= self.fallible_read_bit()? << shift;
        }
        Ok(value)
    }

    fn align_to_byte(&mut self) {
        self.bit_buf = 0;
        self.bit_count = 0;
    }

    fn byte_position(&self) -> usize {
        self.byte_pos
    }
}

struct HuffmanTable {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl HuffmanTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, InflateError> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &length in lengths {
            if usize::from(length) > MAX_BITS {
                return Err(InflateError::InvalidHuffmanTable);
            }
            if length > 0 {
                counts[usize::from(length)] += 1;
            }
        }
        // Reject over-subscribed code sets. Incomplete sets are legal for
        // distance trees with a single code; decoding catches unused codes.
        let mut left: i32 = 1;
        for &count in counts.iter().skip(1) {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(InflateError::InvalidHuffmanTable);
            }
        }
        let mut offsets = [0u16; MAX_BITS + 1];
        let mut total = 0u16;
        for bits in 1..=MAX_BITS {
            offsets[bits] = total;
            total += counts[bits];
        }
        let mut symbols = vec![0u16; usize::from(total)];
        for (symbol, &length) in lengths.iter().enumerate() {
            if length > 0 {
                let index = usize::from(offsets[usize::from(length)]);
                symbols[index] =
                    u16::try_from(symbol).map_err(|_| InflateError::InvalidHuffmanTable)?;
                offsets[usize::from(length)] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, InflateError> {
        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0usize;
        for length in 1..=MAX_BITS {
            code = (code << 1) | reader.fallible_read_bit()?;
            let count = u32::from(self.counts[length]);
            if code >= first && code - first < count {
                let symbol_index = index + (code - first) as usize;
                return self
                    .symbols
                    .get(symbol_index)
                    .copied()
                    .ok_or(InflateError::InvalidHuffmanTable);
            }
            index += count as usize;
            first = (first + count) << 1;
        }
        Err(InflateError::InvalidSymbol)
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn fixed_tables() -> Result<(HuffmanTable, HuffmanTable), InflateError> {
    let mut lit_lengths = vec![0u8; 288];
    for (symbol, length) in lit_lengths.iter_mut().enumerate() {
        *length = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_lengths = vec![5u8; 32];
    Ok((
        HuffmanTable::from_lengths(&lit_lengths)?,
        HuffmanTable::from_lengths(&dist_lengths)?,
    ))
}

fn dynamic_tables(
    reader: &mut BitReader<'_>,
) -> Result<(HuffmanTable, HuffmanTable), InflateError> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err(InflateError::InvalidHuffmanTable);
    }
    let mut code_lengths = [0u8; 19];
    for &index in CODE_LENGTH_ORDER.iter().take(hclen) {
        code_lengths[index] = reader.read_bits(3)? as u8;
    }
    let code_table = HuffmanTable::from_lengths(&code_lengths)?;
    let total = hlit + hdist;
    let mut lengths = Vec::with_capacity(total);
    while lengths.len() < total {
        let symbol = code_table.decode(reader)?;
        match symbol {
            0..=15 => lengths.push(symbol as u8),
            16 => {
                let previous = *lengths.last().ok_or(InflateError::InvalidHuffmanTable)?;
                let repeat = reader.read_bits(2)? as usize + 3;
                if lengths.len() + repeat > total {
                    return Err(InflateError::InvalidHuffmanTable);
                }
                lengths.extend(std::iter::repeat_n(previous, repeat));
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                if lengths.len() + repeat > total {
                    return Err(InflateError::InvalidHuffmanTable);
                }
                lengths.extend(std::iter::repeat_n(0u8, repeat));
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                if lengths.len() + repeat > total {
                    return Err(InflateError::InvalidHuffmanTable);
                }
                lengths.extend(std::iter::repeat_n(0u8, repeat));
            }
            _ => return Err(InflateError::InvalidHuffmanTable),
        }
    }
    let lit = HuffmanTable::from_lengths(&lengths[..hlit])?;
    let dist = HuffmanTable::from_lengths(&lengths[hlit..])?;
    Ok((lit, dist))
}

fn inflate_block_body(
    reader: &mut BitReader<'_>,
    lit: &HuffmanTable,
    dist: &HuffmanTable,
    output: &mut Vec<u8>,
    max_output: usize,
) -> Result<(), InflateError> {
    loop {
        let symbol = lit.decode(reader)?;
        match symbol {
            0..=255 => {
                if output.len() >= max_output {
                    return Err(InflateError::OutputTooLarge);
                }
                output.push(symbol as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let index = usize::from(symbol - 257);
                let length = u32::from(LENGTH_BASE[index])
                    + reader.read_bits(u32::from(LENGTH_EXTRA[index]))?;
                let dist_symbol = usize::from(dist.decode(reader)?);
                let base = *DISTANCE_BASE
                    .get(dist_symbol)
                    .ok_or(InflateError::InvalidDistance)?;
                let distance = u32::from(base)
                    + reader.read_bits(u32::from(
                        *DISTANCE_EXTRA
                            .get(dist_symbol)
                            .ok_or(InflateError::InvalidDistance)?,
                    ))?;
                let distance = distance as usize;
                if distance == 0 || distance > output.len() || distance > WINDOW_SIZE {
                    return Err(InflateError::InvalidDistance);
                }
                let length = length as usize;
                if output.len() + length > max_output {
                    return Err(InflateError::OutputTooLarge);
                }
                for _ in 0..length {
                    let source_index = output.len() - distance;
                    let byte = output[source_index];
                    output.push(byte);
                }
            }
            _ => return Err(InflateError::InvalidSymbol),
        }
    }
}

fn inflate_raw(input: &[u8], max_output: usize) -> Result<(Vec<u8>, usize), InflateError> {
    let mut reader = BitReader::new(input);
    let mut output = Vec::new();
    loop {
        let final_block = reader.read_bits(1)?;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_to_byte();
                let pos = reader.byte_position();
                let header = input.get(pos..pos + 4).ok_or(InflateError::Truncated)?;
                let len = u16::from_le_bytes([header[0], header[1]]);
                let nlen = u16::from_le_bytes([header[2], header[3]]);
                if len != !nlen {
                    return Err(InflateError::InvalidStoredBlock);
                }
                let start = pos + 4;
                let end = start + usize::from(len);
                let data = input.get(start..end).ok_or(InflateError::Truncated)?;
                if output.len() + data.len() > max_output {
                    return Err(InflateError::OutputTooLarge);
                }
                output.extend_from_slice(data);
                let next = BitReader {
                    data: input,
                    byte_pos: end,
                    bit_buf: 0,
                    bit_count: 0,
                };
                reader = next;
            }
            1 => {
                let (lit, dist) = fixed_tables()?;
                inflate_block_body(&mut reader, &lit, &dist, &mut output, max_output)?;
            }
            2 => {
                let (lit, dist) = dynamic_tables(&mut reader)?;
                inflate_block_body(&mut reader, &lit, &dist, &mut output, max_output)?;
            }
            _ => return Err(InflateError::InvalidBlockType),
        }
        if final_block == 1 {
            break;
        }
    }
    reader.align_to_byte();
    Ok((output, reader.byte_position()))
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

/// Decompresses a zlib stream (RFC 1950) with a hard output cap.
pub(crate) fn zlib_decompress(input: &[u8], max_output: usize) -> Result<Vec<u8>, InflateError> {
    let header = input.get(..2).ok_or(InflateError::Truncated)?;
    let cmf = header[0];
    let flg = header[1];
    if cmf & 0x0F != 8 || cmf >> 4 > 7 || (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 {
        return Err(InflateError::InvalidZlibHeader);
    }
    if flg & 0x20 != 0 {
        return Err(InflateError::PresetDictionaryUnsupported);
    }
    let (output, consumed) = inflate_raw(&input[2..], max_output)?;
    let checksum_start = 2 + consumed;
    let checksum_bytes = input
        .get(checksum_start..checksum_start + 4)
        .ok_or(InflateError::Truncated)?;
    let expected = u32::from_be_bytes([
        checksum_bytes[0],
        checksum_bytes[1],
        checksum_bytes[2],
        checksum_bytes[3],
    ]);
    if adler32(&output) != expected {
        return Err(InflateError::AdlerMismatch);
    }
    if checksum_start + 4 != input.len() {
        return Err(InflateError::TrailingData);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_inflate_stored_block_stream() {
        // zlib header 0x78 0x01, stored block "hi", adler32("hi").
        let input = [
            0x78, 0x01, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0x01, 0x3B, 0x00, 0xD2,
        ];
        let output = zlib_decompress(&input, 16).unwrap();
        assert_eq!(output, b"hi");
    }

    #[test]
    fn should_reject_output_over_limit() {
        let input = [
            0x78, 0x01, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0x01, 0x3B, 0x00, 0xD2,
        ];
        assert_eq!(
            zlib_decompress(&input, 1),
            Err(InflateError::OutputTooLarge)
        );
    }

    #[test]
    fn should_reject_bad_adler_checksum() {
        let input = [
            0x78, 0x01, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0x00, 0x00, 0x00, 0x00,
        ];
        assert_eq!(
            zlib_decompress(&input, 16),
            Err(InflateError::AdlerMismatch)
        );
    }
}
