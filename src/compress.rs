use std::{
    io::prelude::*,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use brotli::{CompressorWriter, enc::BrotliEncoderParams};
use flate2::{Compression, write::GzEncoder};
use rayon::prelude::*;

use crate::{ignorer::StatiskIgnore, utils::append_extension};

const VALID_EXTENSIONS: [&str; 13] = [
    "html", "css", "js", "xml", "cjs", "mjs", "json", "txt", "svg", "map", "ttf", "otf", "eot",
];

pub fn folder(folder: &Path) -> Result<()> {
    let files: Vec<PathBuf> = StatiskIgnore::walk_dir(folder)
        .filter(|f| is_compressible(f))
        .collect();

    files.par_iter().try_for_each(|f| compress(f))
}

fn compress(path: &Path) -> Result<()> {
    let content = std::fs::read(path)?;

    let mut gzip = GzEncoder::new(Vec::new(), Compression::best());
    gzip.write_all(&content)?;
    write_if_smaller(path, "gz", &content, &gzip.finish()?)?;

    let params = BrotliEncoderParams::default();
    let mut brotli = CompressorWriter::with_params(Vec::new(), 4096, &params);
    brotli.write_all(&content)?;
    write_if_smaller(path, "br", &content, &brotli.into_inner())?;

    let mut zstd = zstd::stream::Encoder::new(Vec::new(), 19)?;
    zstd.write_all(&content)?;
    write_if_smaller(path, "zst", &content, &zstd.finish()?)
}

fn write_if_smaller(path: &Path, extension: &str, content: &[u8], compressed: &[u8]) -> Result<()> {
    if compressed.len() >= content.len() {
        return Ok(());
    }

    let target = append_extension(path, extension);
    std::fs::write(&target, compressed)
        .with_context(|| format!("failed to write {}", target.display()))
}

fn is_compressible(path: &Path) -> bool {
    let is_valid_extension = path
        .extension()
        .is_some_and(|ext| VALID_EXTENSIONS.iter().any(|valid_ext| ext == *valid_ext));

    path.is_file() && is_valid_extension
}
