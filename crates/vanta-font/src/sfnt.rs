//! SFNT and WOFF container parsing into a table map.

use std::collections::BTreeMap;

use crate::reader::{Reader, slice_at};
use crate::{FontError, FontLimits};

/// Parsed container tables keyed by 4-byte tag.
pub(crate) type Tables = BTreeMap<[u8; 4], Vec<u8>>;

fn tag(bytes: &[u8]) -> [u8; 4] {
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

/// Returns true when the data starts with WOFF2 signature.
pub(crate) fn is_woff2(data: &[u8]) -> bool {
    data.get(0..4) == Some(b"wOF2")
}

/// Parses a TTF/OTF/WOFF container into its tables.
pub(crate) fn parse_tables(data: &[u8], limits: &FontLimits) -> Result<Tables, FontError> {
    if data.len() > limits.max_input_bytes {
        return Err(FontError::InputTooLarge);
    }
    if data.len() < 12 {
        return Err(FontError::InvalidContainer("file shorter than sfnt header"));
    }
    let signature = tag(&data[0..4]);
    if signature == *b"wOFF" {
        parse_woff(data, limits)
    } else if is_woff2(data) {
        Err(FontError::Unsupported(
            "WOFF2 requires Brotli decoding; not implemented",
        ))
    } else if signature == *b"ttcf" {
        Err(FontError::Unsupported(
            "TrueType collections are not supported",
        ))
    } else {
        parse_sfnt(data, limits)
    }
}

fn parse_sfnt(data: &[u8], limits: &FontLimits) -> Result<Tables, FontError> {
    let mut reader = Reader::new(data);
    let _version = reader.read_u32()?;
    let num_tables = usize::from(reader.read_u16()?);
    let _search_range = reader.read_u16()?;
    let _entry_selector = reader.read_u16()?;
    let _range_shift = reader.read_u16()?;
    if num_tables == 0 {
        return Err(FontError::InvalidContainer("font has no tables"));
    }
    if num_tables > limits.max_tables {
        return Err(FontError::LimitExceeded("font table count"));
    }
    let mut tables = Tables::new();
    for _ in 0..num_tables {
        let table_tag = tag(reader.read_bytes(4)?);
        let _checksum = reader.read_u32()?;
        let offset = usize::try_from(reader.read_u32()?)
            .map_err(|_| FontError::InvalidContainer("table offset overflow"))?;
        let length = usize::try_from(reader.read_u32()?)
            .map_err(|_| FontError::InvalidContainer("table length overflow"))?;
        if length > limits.max_input_bytes {
            return Err(FontError::LimitExceeded("font table size"));
        }
        let contents = slice_at(data, offset, length)?;
        if tables.insert(table_tag, contents.to_vec()).is_some() {
            return Err(FontError::InvalidContainer("duplicate sfnt table tag"));
        }
    }
    Ok(tables)
}

fn parse_woff(data: &[u8], limits: &FontLimits) -> Result<Tables, FontError> {
    let mut reader = Reader::new(data);
    let _signature = reader.read_u32()?;
    let flavor = reader.read_u32()?;
    let _length = reader.read_u32()?;
    let num_tables = usize::from(reader.read_u16()?);
    let _reserved = reader.read_u16()?;
    let _total_sfnt_size = reader.read_u32()?;
    let _major_version = reader.read_u16()?;
    let _minor_version = reader.read_u16()?;
    let meta_offset = reader.read_u32()?;
    let meta_length = reader.read_u32()?;
    let _meta_orig_length = reader.read_u32()?;
    let priv_offset = reader.read_u32()?;
    let priv_length = reader.read_u32()?;

    if flavor == u32::from_be_bytes(*b"ttcf") {
        return Err(FontError::Unsupported(
            "TrueType collections are not supported",
        ));
    }
    if num_tables == 0 {
        return Err(FontError::InvalidContainer("WOFF has no tables"));
    }
    if num_tables > limits.max_tables {
        return Err(FontError::LimitExceeded("WOFF table count"));
    }
    for (offset, length, name) in [
        (meta_offset, meta_length, "WOFF metadata"),
        (priv_offset, priv_length, "WOFF private data"),
    ] {
        if length != 0 {
            let offset = usize::try_from(offset).map_err(|_| FontError::InvalidContainer(name))?;
            let length = usize::try_from(length).map_err(|_| FontError::InvalidContainer(name))?;
            slice_at(data, offset, length).map_err(|_| FontError::InvalidContainer(name))?;
        }
    }
    let mut tables = Tables::new();
    for _ in 0..num_tables {
        let table_tag = tag(reader.read_bytes(4)?);
        let offset = usize::try_from(reader.read_u32()?)
            .map_err(|_| FontError::InvalidContainer("WOFF table offset overflow"))?;
        let comp_length = usize::try_from(reader.read_u32()?)
            .map_err(|_| FontError::InvalidContainer("WOFF compressed length overflow"))?;
        let orig_length = usize::try_from(reader.read_u32()?)
            .map_err(|_| FontError::InvalidContainer("WOFF original length overflow"))?;
        let _orig_checksum = reader.read_u32()?;
        if orig_length > limits.max_input_bytes {
            return Err(FontError::LimitExceeded("WOFF table size"));
        }
        if comp_length > orig_length {
            return Err(FontError::InvalidContainer(
                "WOFF compressed table larger than original",
            ));
        }
        let compressed = slice_at(data, offset, comp_length)?;
        let contents = if comp_length == orig_length {
            compressed.to_vec()
        } else {
            let decoded = vanta_network::zlib_decompress(compressed, orig_length)
                .map_err(|_| FontError::Decompression)?;
            if decoded.len() != orig_length {
                return Err(FontError::InvalidContainer(
                    "WOFF table length mismatch after decompression",
                ));
            }
            decoded
        };
        if tables.insert(table_tag, contents).is_some() {
            return Err(FontError::InvalidContainer("duplicate WOFF table tag"));
        }
    }
    Ok(tables)
}
