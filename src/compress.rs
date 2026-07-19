use std::{io::prelude::*, path::Path};

use anyhow::{Context, Result};
use brotli::{CompressorWriter, enc::BrotliEncoderParams};
use flate2::{Compression, write::GzEncoder};
use walkdir::DirEntry;

use crate::utils::{append_extension, find_files};

const VALID_EXTENSIONS: [&str; 15] = [
    "html", "css", "js", "xml", "css", "cjs", "mjs", "json", "txt", "svg", "map", "ttf", "otf",
    "woff2", "eot",
];

pub fn folder(folder: &Path) -> Result<()> {
    find_files(folder, compressible_files).try_for_each(|f| {
        let content = std::fs::read(&f)?;
        let gzip = append_extension(&f, "gz");

        let mut gzip_encoder = GzEncoder::new(Vec::new(), Compression::best());
        gzip_encoder.write_all(&content)?;
        let gzipped = gzip_encoder.finish()?;

        let brotli = append_extension(&f, "br");
        let brotli_params = BrotliEncoderParams::default();
        let mut brotli_encoder = CompressorWriter::with_params(Vec::new(), 4096, &brotli_params);
        brotli_encoder.write_all(&content)?;

        let zstd = append_extension(&f, "zst");
        let mut zstd_encoder = zstd::stream::Encoder::new(Vec::new(), 19).unwrap();
        zstd_encoder.write_all(&content)?;

        std::fs::write(gzip, gzipped).context("Failed to write gzipped file")?;
        std::fs::write(brotli, brotli_encoder.into_inner())
            .context("Failed to write brotli file")?;
        std::fs::write(zstd, zstd_encoder.finish()?).context("failed to write zstd file")
    })
}

fn compressible_files(entry: &DirEntry) -> bool {
    let is_file = entry.file_type().is_file();
    let is_valid_extension = entry
        .path()
        .extension()
        .is_some_and(|ext| VALID_EXTENSIONS.iter().any(|valid_ext| ext == *valid_ext));

    is_file && is_valid_extension
}
