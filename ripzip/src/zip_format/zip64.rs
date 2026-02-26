use byteorder::{LittleEndian, WriteBytesExt};
use std::io::Write;

use super::{VERSION_MADE_BY, VERSION_NEEDED_ZIP64, ZIP64_EOCD_LOCATOR_SIGNATURE, ZIP64_EOCD_SIGNATURE};

/// ZIP64 End of Central Directory Record.
pub struct Zip64Eocd {
    pub version_made_by: u16,
    pub version_needed: u16,
    pub disk_number: u32,
    pub disk_with_central_dir: u32,
    pub num_entries_this_disk: u64,
    pub num_entries_total: u64,
    pub central_dir_size: u64,
    pub central_dir_offset: u64,
}

impl Zip64Eocd {
    pub fn new(
        num_entries: u64,
        central_dir_size: u64,
        central_dir_offset: u64,
    ) -> Self {
        Self {
            version_made_by: VERSION_MADE_BY,
            version_needed: VERSION_NEEDED_ZIP64,
            disk_number: 0,
            disk_with_central_dir: 0,
            num_entries_this_disk: num_entries,
            num_entries_total: num_entries,
            central_dir_size,
            central_dir_offset,
        }
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_u32::<LittleEndian>(ZIP64_EOCD_SIGNATURE)?;
        writer.write_u64::<LittleEndian>(44)?; // size of remaining record
        writer.write_u16::<LittleEndian>(self.version_made_by)?;
        writer.write_u16::<LittleEndian>(self.version_needed)?;
        writer.write_u32::<LittleEndian>(self.disk_number)?;
        writer.write_u32::<LittleEndian>(self.disk_with_central_dir)?;
        writer.write_u64::<LittleEndian>(self.num_entries_this_disk)?;
        writer.write_u64::<LittleEndian>(self.num_entries_total)?;
        writer.write_u64::<LittleEndian>(self.central_dir_size)?;
        writer.write_u64::<LittleEndian>(self.central_dir_offset)?;
        Ok(())
    }
}

/// ZIP64 End of Central Directory Locator.
pub struct Zip64EocdLocator {
    pub disk_with_zip64_eocd: u32,
    pub zip64_eocd_offset: u64,
    pub total_disks: u32,
}

impl Zip64EocdLocator {
    pub fn new(zip64_eocd_offset: u64) -> Self {
        Self {
            disk_with_zip64_eocd: 0,
            zip64_eocd_offset,
            total_disks: 1,
        }
    }

    pub fn write_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_u32::<LittleEndian>(ZIP64_EOCD_LOCATOR_SIGNATURE)?;
        writer.write_u32::<LittleEndian>(self.disk_with_zip64_eocd)?;
        writer.write_u64::<LittleEndian>(self.zip64_eocd_offset)?;
        writer.write_u32::<LittleEndian>(self.total_disks)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_zip64_eocd_size() {
        let eocd = Zip64Eocd::new(100, 5000, 10000);
        let mut buf = Vec::new();
        eocd.write_to(&mut buf).unwrap();
        assert_eq!(buf.len(), 56); // 4 + 8 + 2 + 2 + 4 + 4 + 8 + 8 + 8 + 8
    }

    #[test]
    fn test_zip64_locator_size() {
        let locator = Zip64EocdLocator::new(12345);
        let mut buf = Vec::new();
        locator.write_to(&mut buf).unwrap();
        assert_eq!(buf.len(), 20); // 4 + 4 + 8 + 4
    }

    #[test]
    fn test_zip64_eocd_signature() {
        let eocd = Zip64Eocd::new(1, 46, 0);
        let mut buf = Vec::new();
        eocd.write_to(&mut buf).unwrap();
        assert_eq!(&buf[0..4], &ZIP64_EOCD_SIGNATURE.to_le_bytes());
    }
}
