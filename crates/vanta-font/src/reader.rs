//! Bounds-checked big-endian reader for binary font tables.

use crate::FontError;

/// Cursor over a byte slice with checked reads.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub(crate) const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub(crate) const fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub(crate) fn skip(&mut self, count: usize) -> Result<(), FontError> {
        let next = self
            .pos
            .checked_add(count)
            .ok_or(FontError::InvalidTable("offset overflow"))?;
        if next > self.data.len() {
            return Err(FontError::InvalidTable("truncated data"));
        }
        self.pos = next;
        Ok(())
    }

    pub(crate) fn read_bytes(&mut self, count: usize) -> Result<&'a [u8], FontError> {
        let end = self
            .pos
            .checked_add(count)
            .ok_or(FontError::InvalidTable("length overflow"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or(FontError::InvalidTable("truncated data"))?;
        self.pos = end;
        Ok(slice)
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8, FontError> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or(FontError::InvalidTable("truncated data"))?;
        self.pos += 1;
        Ok(byte)
    }

    pub(crate) fn read_i8(&mut self) -> Result<i8, FontError> {
        Ok(self.read_u8()? as i8)
    }

    pub(crate) fn read_u16(&mut self) -> Result<u16, FontError> {
        let bytes = self.read_bytes(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn read_i16(&mut self) -> Result<i16, FontError> {
        let bytes = self.read_bytes(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32, FontError> {
        let bytes = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

/// Reads a big-endian `u16` at `offset`.
pub(crate) fn u16_at(data: &[u8], offset: usize) -> Result<u16, FontError> {
    let end = offset
        .checked_add(2)
        .ok_or(FontError::InvalidTable("offset overflow"))?;
    let slice = data
        .get(offset..end)
        .ok_or(FontError::InvalidTable("truncated data"))?;
    Ok(u16::from_be_bytes([slice[0], slice[1]]))
}

/// Reads a big-endian `i16` at `offset`.
pub(crate) fn i16_at(data: &[u8], offset: usize) -> Result<i16, FontError> {
    Ok(u16_at(data, offset)? as i16)
}

/// Reads a big-endian `u32` at `offset`.
pub(crate) fn u32_at(data: &[u8], offset: usize) -> Result<u32, FontError> {
    let end = offset
        .checked_add(4)
        .ok_or(FontError::InvalidTable("offset overflow"))?;
    let slice = data
        .get(offset..end)
        .ok_or(FontError::InvalidTable("truncated data"))?;
    Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Returns a checked subslice.
pub(crate) fn slice_at(data: &[u8], offset: usize, length: usize) -> Result<&[u8], FontError> {
    let end = offset
        .checked_add(length)
        .ok_or(FontError::InvalidTable("offset overflow"))?;
    data.get(offset..end)
        .ok_or(FontError::InvalidTable("range out of bounds"))
}

/// F2Dot14 to `f32`.
pub(crate) fn f2dot14_to_f32(value: i16) -> f32 {
    f32::from(value) / 16384.0
}
