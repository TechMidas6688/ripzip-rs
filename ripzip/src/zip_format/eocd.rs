use byteorder::{LittleEndian, WriteBytesExt};
use std::io::Write;

use super::{EOCD_SIGNATURE, zip64_overflow_u16, zip64_overflow_u32};

/// End of Central Directory Record.
pub struct Eocd {
    pub disk_number: u16,
    pub disk_with_central_dir: u16,
    pub num_entries_this_disk: u64,
    pub num_entries_total: u64,
    pub central_dir_size: u64,
    pub central_dir_offset: u64,
}

impl Eocd {
    pub fn new(
        num_entries: u64,
        central_dir_size: u64,
        central_dir_offset: u64,
    ) -> Self {
        Self {
            disk_number: 0,
            disk_with_central_dir: 0,
            num_entries_this_disk: num_entries,
            num_entries_total: num_entries,
            central_dir_size,
            central_dir_offset,
        }
    }

    pub fn needs_zip64(&self) -> bool {
        self.num_entries_total >= 0xFFFF
            || self.central_dir_size >= 0xFFFFFFFF
            || self.central_dir_offset >= 0xFFFFFFFF
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_u32::<LittleEndian>(EOCD_SIGNATURE)?;
        writer.write_u16::<LittleEndian>(self.disk_number)?;
        writer.write_u16::<LittleEndian>(self.disk_with_central_dir)?;
        writer.write_u16::<LittleEndian>(zip64_overflow_u16(self.num_entries_this_disk))?;
        writer.write_u16::<LittleEndian>(zip64_overflow_u16(self.num_entries_total))?;
        writer.write_u32::<LittleEndian>(zip64_overflow_u32(self.central_dir_size))?;
        writer.write_u32::<LittleEndian>(zip64_overflow_u32(self.central_dir_offset))?;
        writer.write_u16::<LittleEndian>(0)?; // comment length
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eocd_size() {
        let eocd = Eocd::new(10, 500, 1000);
        let mut buf = Vec::new();
        eocd.write_to(&mut buf).unwrap();
        assert_eq!(buf.len(), 22); // Fixed EOCD size
    }

    #[test]
    fn test_eocd_signature() {
        let eocd = Eocd::new(1, 46, 0);
        let mut buf = Vec::new();
        eocd.write_to(&mut buf).unwrap();
        assert_eq!(&buf[0..4], &EOCD_SIGNATURE.to_le_bytes());
    }

    #[test]
    fn test_eocd_needs_zip64() {
        let eocd = Eocd::new(0xFFFF, 100, 100);
        assert!(eocd.needs_zip64());

        let eocd = Eocd::new(100, 0xFFFFFFFF, 100);
        assert!(eocd.needs_zip64());

        let eocd = Eocd::new(100, 100, 0xFFFFFFFF);
        assert!(eocd.needs_zip64());

        let eocd = Eocd::new(100, 100, 100);
        assert!(!eocd.needs_zip64());
    }
}
