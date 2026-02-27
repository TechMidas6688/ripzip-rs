use byteorder::{LittleEndian, WriteBytesExt};
use std::io::Write;

use super::{
    zip64_overflow_u32, CENTRAL_DIR_HEADER_SIGNATURE, COMPRESSION_ZSTD, VERSION_MADE_BY,
    VERSION_NEEDED_DEFLATE, VERSION_NEEDED_ZIP64, VERSION_NEEDED_ZSTD, ZIP64_EXTRA_FIELD_TAG,
};

/// Represents a central directory entry in the ZIP archive.
pub struct CentralDirEntry<'a> {
    pub version_made_by: u16,
    pub version_needed: u16,
    pub general_purpose_flags: u16,
    pub compression_method: u16,
    pub last_mod_time: u16,
    pub last_mod_date: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub file_name: &'a [u8],
    pub external_attributes: u32,
    pub local_header_offset: u64,
}

impl<'a> CentralDirEntry<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        file_name: &'a [u8],
        compression_method: u16,
        crc32: u32,
        compressed_size: u64,
        uncompressed_size: u64,
        local_header_offset: u64,
        last_mod_time: u16,
        last_mod_date: u16,
        is_directory: bool,
    ) -> Self {
        let needs_zip64 = compressed_size >= 0xFFFFFFFF
            || uncompressed_size >= 0xFFFFFFFF
            || local_header_offset >= 0xFFFFFFFF;
        let version_needed = if needs_zip64 {
            VERSION_NEEDED_ZIP64.max(if compression_method == COMPRESSION_ZSTD {
                VERSION_NEEDED_ZSTD
            } else {
                VERSION_NEEDED_ZIP64
            })
        } else if compression_method == COMPRESSION_ZSTD {
            VERSION_NEEDED_ZSTD
        } else {
            VERSION_NEEDED_DEFLATE
        };

        Self {
            version_made_by: VERSION_MADE_BY,
            version_needed,
            general_purpose_flags: 1 << 11, // UTF-8
            compression_method,
            last_mod_time,
            last_mod_date,
            crc32,
            compressed_size,
            uncompressed_size,
            file_name,
            external_attributes: if is_directory {
                super::EXTERNAL_ATTR_DIR
            } else {
                super::EXTERNAL_ATTR_FILE
            },
            local_header_offset,
        }
    }

    pub fn needs_zip64(&self) -> bool {
        self.compressed_size >= 0xFFFFFFFF
            || self.uncompressed_size >= 0xFFFFFFFF
            || self.local_header_offset >= 0xFFFFFFFF
    }

    fn extra_field_length(&self) -> u16 {
        if self.needs_zip64() {
            // tag(2) + size(2) + uncompressed(8) + compressed(8) + offset(8)
            28
        } else {
            0
        }
    }

    /// Total size of this central directory entry.
    pub fn entry_size(&self) -> u64 {
        46 + self.file_name.len() as u64 + self.extra_field_length() as u64
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_u32::<LittleEndian>(CENTRAL_DIR_HEADER_SIGNATURE)?;
        writer.write_u16::<LittleEndian>(self.version_made_by)?;
        writer.write_u16::<LittleEndian>(self.version_needed)?;
        writer.write_u16::<LittleEndian>(self.general_purpose_flags)?;
        writer.write_u16::<LittleEndian>(self.compression_method)?;
        writer.write_u16::<LittleEndian>(self.last_mod_time)?;
        writer.write_u16::<LittleEndian>(self.last_mod_date)?;
        writer.write_u32::<LittleEndian>(self.crc32)?;
        writer.write_u32::<LittleEndian>(zip64_overflow_u32(self.compressed_size))?;
        writer.write_u32::<LittleEndian>(zip64_overflow_u32(self.uncompressed_size))?;
        writer.write_u16::<LittleEndian>(self.file_name.len() as u16)?;
        writer.write_u16::<LittleEndian>(self.extra_field_length())?;
        writer.write_u16::<LittleEndian>(0)?; // file comment length
        writer.write_u16::<LittleEndian>(0)?; // disk number start
        writer.write_u16::<LittleEndian>(0)?; // internal file attributes
        writer.write_u32::<LittleEndian>(self.external_attributes)?;
        writer.write_u32::<LittleEndian>(zip64_overflow_u32(self.local_header_offset))?;
        writer.write_all(self.file_name)?;

        if self.needs_zip64() {
            writer.write_u16::<LittleEndian>(ZIP64_EXTRA_FIELD_TAG)?;
            writer.write_u16::<LittleEndian>(24)?; // data size
            writer.write_u64::<LittleEndian>(self.uncompressed_size)?;
            writer.write_u64::<LittleEndian>(self.compressed_size)?;
            writer.write_u64::<LittleEndian>(self.local_header_offset)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_central_dir_entry_size() {
        let entry = CentralDirEntry::new(b"test.txt", 8, 0x12345678, 100, 200, 0, 0, 0, false);
        assert_eq!(entry.entry_size(), 46 + 8); // 46 fixed + 8 filename
    }

    #[test]
    fn test_central_dir_roundtrip() {
        let entry = CentralDirEntry::new(
            b"hello.txt",
            8,
            0xAABBCCDD,
            50,
            100,
            300,
            0x1234,
            0x5678,
            false,
        );
        let mut buf = Vec::new();
        entry.write_to(&mut buf).unwrap();

        assert_eq!(buf.len(), entry.entry_size() as usize);
        assert_eq!(&buf[0..4], &CENTRAL_DIR_HEADER_SIGNATURE.to_le_bytes());
    }

    #[test]
    fn test_central_dir_zip64() {
        let entry = CentralDirEntry::new(
            b"big.bin",
            8,
            0,
            0x1_0000_0000,
            0x2_0000_0000,
            0x3_0000_0000,
            0,
            0,
            false,
        );
        assert!(entry.needs_zip64());
        assert_eq!(entry.extra_field_length(), 28);
    }

    #[test]
    fn test_central_dir_directory() {
        let entry = CentralDirEntry::new(b"subdir/", 0, 0, 0, 0, 0, 0, 0, true);
        assert_eq!(entry.external_attributes, super::super::EXTERNAL_ATTR_DIR);
    }
}
