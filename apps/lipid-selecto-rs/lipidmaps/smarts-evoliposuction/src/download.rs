// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the smarts-evoliposuction project

//! Download `LMSD.sdf.zip` from LIPID MAPS and convert to LMSD TSV using [`sdf`].

mod sdf;

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

use sdf::to_lmsd_tsv;

/// The canonical LMSD download URL.
pub const LIPIDMAPS_LMSD_URL: &str = "https://www.lipidmaps.org/files/?file=LMSD&ext=sdf.zip";

/// Maximum uncompressed SDF byte size accepted when extracting an LMSD zip archive (512 MiB).
pub const MAX_SDF_BYTES: u64 = 512 * 1024 * 1024;

/// Extract and convert the first entry of a zip archive to LMSD-format TSV.
///
/// `zip_path` should point to a `.sdf.zip` file. The function reads the
/// first `.sdf` entry up to [`MAX_SDF_BYTES`], extracts the 19 LMSD columns,
/// retains records with non-empty `SMILES` and `LM_ID`, and returns the TSV
/// text plus the record count.
///
/// On native targets this uses the [`zip`] crate for extraction.
///
/// # Errors
///
/// Returns an error if the zip file cannot be read, parsed, or exceeds [`MAX_SDF_BYTES`].
pub fn sdf_zip_to_tsv(zip_path: &Path) -> Result<(String, usize), SdfConvertError> {
    let reader = BufReader::new(File::open(zip_path)?);
    sdf_zip_to_tsv_from_reader(reader)
}

fn sdf_zip_to_tsv_from_reader<R: Read + Seek>(
    reader: R,
) -> Result<(String, usize), SdfConvertError> {
    sdf_zip_to_tsv_from_reader_bounded(reader, MAX_SDF_BYTES)
}

fn sdf_zip_to_tsv_from_reader_bounded<R: Read + Seek>(
    reader: R,
    max_bytes: u64,
) -> Result<(String, usize), SdfConvertError> {
    let mut archive = zip::ZipArchive::new(reader)?;

    // Find the first .sdf entry in the archive.
    let mut entry_name: Option<String> = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name()?;
        if name.to_ascii_lowercase().ends_with(".sdf") {
            entry_name = Some(name.into_owned());
            break;
        }
    }
    let entry_name = entry_name.ok_or(SdfConvertError::NoSdfEntry)?;

    let entry = archive.by_name(&entry_name)?;
    if entry.size() > max_bytes {
        return Err(SdfConvertError::ArchiveTooLarge { limit: max_bytes });
    }
    let mut buf = Vec::new();
    entry
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)?;
    if u64::try_from(buf.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(SdfConvertError::ArchiveTooLarge { limit: max_bytes });
    }
    let sdf_text = String::from_utf8(buf)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;

    Ok(to_lmsd_tsv(&sdf_text))
}

#[derive(Debug, thiserror::Error)]
pub enum SdfConvertError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("no .sdf entry found in zip archive")]
    NoSdfEntry,
    #[error("SDF entry exceeds maximum uncompressed size of {limit} bytes")]
    ArchiveTooLarge { limit: u64 },
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "tests unwrap fixtures to fail-fast rather than assert on the error"
)]
mod tests {
    use super::*;

    fn make_sample_sdf() -> String {
        r"  CDK     2DS

  3  2  0  0  0  0  0  0  0  0999 V2000
    1.0000    0.0000    0.0000 C  0  0  0  0  0  0  0  0  0  0  0  0
    2.0000    0.0000    0.0000 C  0  0  0  0  0  0  0  0  0  0  0  0
  1  2  1  0
M  END
> <LM_ID>
LMFA00000001

> <NAME>
Test FA

> <SMILES>
CC

> <MAIN_CLASS>
Fatty Acyls [FA01]

$$$$
"
        .to_string()
    }

    #[test]
    fn sdf_zip_to_tsv_from_bytes_converts() {
        use std::io::Write;
        let sdf_text = make_sample_sdf();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("LMSD.sdf", options).unwrap();
            zip.write_all(sdf_text.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let data = buf.into_inner();
        let (tsv, count) = sdf_zip_to_tsv_from_reader(std::io::Cursor::new(data)).unwrap();
        assert_eq!(count, 1);
        assert!(tsv.contains("LMFA00000001\tTest FA"));
    }

    #[test]
    fn sdf_zip_to_tsv_missing_file() {
        let result = sdf_zip_to_tsv(std::path::Path::new("/nonexistent.zip"));
        assert!(matches!(result, Err(SdfConvertError::Io(_))));
    }

    #[test]
    fn sdf_zip_to_tsv_rejects_entries_exceeding_byte_cap() {
        use std::io::Write;
        let sdf_text = make_sample_sdf();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("LMSD.sdf", options).unwrap();
            zip.write_all(sdf_text.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let err = sdf_zip_to_tsv_from_reader_bounded(std::io::Cursor::new(buf.into_inner()), 32)
            .unwrap_err();
        assert!(matches!(
            err,
            SdfConvertError::ArchiveTooLarge { limit: 32 }
        ));
    }
}
