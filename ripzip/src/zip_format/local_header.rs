use byteorder::{LittleEndian, WriteBytesExt};
use std::io::Write;

use super::{
    COMPRESSION_ZSTD, LOCAL_FILE_HEADER_SIGNATURE, VERSION_NEEDED_DEFLATE,
    VERSION_NEEDED_ZIP64, VERSION_NEEDED_ZSTD, ZIP64_EXTRA_FIELD_TAG, zip64_overflow_u32,
};

/// Represents a local file header in the ZIP archive.
pub struct LocalFileHeader<'a> {
    pub version_needed: u16,
    pub general_purpose_flags: u16,
    pub compression_method: u16,
    pub last_mod_time: u16,
    pub last_mod_date: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub file_name: &'a [u8],
}

impl<'a> LocalFileHeader<'a> {
    pub fn new(
        file_name: &'a [u8],
        compression_method: u16,
        crc32: u32,
        compressed_size: u64,
        uncompressed_size: u64,
        last_mod_time: u16,
        last_mod_date: u16,
    ) -> Self {
        let needs_zip64 = compressed_size >= 0xFFFFFFFF || uncompressed_size >= 0xFFFFFFFF;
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
            version_needed,
            general_purpose_flags: 1 << 11, // UTF-8 filenames
            compression_method,
            last_mod_time,
            last_mod_date,
            crc32,
            compressed_size,
            uncompressed_size,
            file_name,
        }
    }

    pub fn needs_zip64(&self) -> bool {
        self.compressed_size >= 0xFFFFFFFF || self.uncompressed_size >= 0xFFFFFFFF
    }

    /// Total size of this local file header in the archive.
    pub fn header_size(&self) -> u64 {
        30 + self.file_name.len() as u64 + self.extra_field_length() as u64
    }

    fn extra_field_length(&self) -> u16 {
        if self.needs_zip64() {
            20 // tag(2) + size(2) + uncompressed(8) + compressed(8)
        } else {
            0
        }
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_u32::<LittleEndian>(LOCAL_FILE_HEADER_SIGNATURE)?;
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
        writer.write_all(self.file_name)?;

        if self.needs_zip64() {
            writer.write_u16::<LittleEndian>(ZIP64_EXTRA_FIELD_TAG)?;
            writer.write_u16::<LittleEndian>(16)?; // data size
            writer.write_u64::<LittleEndian>(self.uncompressed_size)?;
            writer.write_u64::<LittleEndian>(self.compressed_size)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_header_size() {
        let header = LocalFileHeader::new(b"test.txt", 8, 0x12345678, 100, 200, 0, 0);
        assert_eq!(header.header_size(), 30 + 8); // 30 fixed + 8 filename
    }

    #[test]
    fn test_local_header_roundtrip() {
        let header = LocalFileHeader::new(b"hello.txt", 8, 0xAABBCCDD, 50, 100, 0x1234, 0x5678);
        let mut buf = Vec::new();
        header.write_to(&mut buf).unwrap();

        assert_eq!(buf.len(), header.header_size() as usize);
        // Verify signature
        assert_eq!(&buf[0..4], &LOCAL_FILE_HEADER_SIGNATURE.to_le_bytes());
    }

    #[test]
    fn test_local_header_zip64() {
        let header = LocalFileHeader::new(b"big.bin", 8, 0, 0x1_0000_0000, 0x2_0000_0000, 0, 0);
        assert!(header.needs_zip64());
        assert_eq!(header.extra_field_length(), 20);

        let mut buf = Vec::new();
        header.write_to(&mut buf).unwrap();
        assert_eq!(buf.len(), (30 + 7 + 20) as usize);
    }
}
