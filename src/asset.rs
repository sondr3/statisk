use std::{
    fs::read_to_string,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use anyhow::{Context, Result};
use lightningcss::{
    bundler::{Bundler, FileProvider},
    printer::PrinterOptions,
    stylesheet::ParserOptions,
};
use oxc_span::SourceType;
use serde::Serialize;

use crate::{build_mode::BuildMode, minify, utils::digest_filename};

#[derive(Debug, Clone)]
pub struct PublicFile {
    pub path: PathBuf,
    pub dest: PathBuf,
}

#[derive(Debug, Serialize, Clone)]
pub struct Asset {
    pub source_name: String,
    pub build_path: PathBuf,
    #[serde(skip)]
    pub content: String,
}

static FP: LazyLock<FileProvider> = LazyLock::new(FileProvider::new);

impl Asset {
    pub fn build_css(path: &Path, root: &Path, mode: BuildMode) -> Result<Self> {
        let mut bundler = Bundler::new(&*FP, None, ParserOptions::default());
        let stylesheet = bundler.bundle(path)?;
        let css = stylesheet.to_css(PrinterOptions::default())?;
        let relative = path.strip_prefix(root)?;
        let source_name = relative.to_string_lossy().to_string();

        Ok(match mode {
            BuildMode::Optimized => Self {
                source_name,
                build_path: digest_filename(relative, &css.code),
                content: minify::css(&css.code)?,
            },
            BuildMode::Normal => Self {
                source_name,
                build_path: relative.to_owned(),
                content: css.code,
            },
        })
    }

    pub fn build_js(path: &Path, root: &Path, mode: BuildMode) -> Result<Self> {
        let source = read_to_string(path)?;
        let relative = path.strip_prefix(root)?;
        let source_name = relative.to_string_lossy().to_string();

        let ext = SourceType::from_path(path)?;

        Ok(match mode {
            BuildMode::Optimized => Self {
                source_name,
                build_path: digest_filename(relative, &source),
                content: minify::js(&source, Some(ext))
                    .with_context(|| format!("failed to parse {}", path.display()))?,
            },
            BuildMode::Normal => Self {
                source_name,
                build_path: relative.to_owned(),
                content: source,
            },
        })
    }
}

pub fn is_js(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| ["js", "mjs", "cjs"].contains(&e.to_string_lossy().as_ref()))
}

pub fn is_buildable_css_file(path: &Path) -> bool {
    !path
        .file_name()
        .and_then(|f| f.to_str())
        .is_some_and(|f| f.starts_with('_'))
        && path.extension().is_some_and(|p| p == "css")
}
