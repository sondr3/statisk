use std::{
    fs::read_to_string,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use anyhow::{Context, Result, anyhow};
use lightningcss::{
    bundler::{Bundler, FileProvider},
    printer::PrinterOptions,
    stylesheet::{ParserOptions, StyleSheet},
};
use oxc_span::SourceType;
use parcel_sourcemap::SourceMap;
use serde::Serialize;

use crate::{
    build_mode::BuildMode,
    highlight,
    lua::LuaConfig,
    minify,
    utils::{append_extension, digest_filename},
};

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
    #[serde(skip)]
    pub source_map: Option<String>,
}

pub const HIGHLIGHT_CSS: &str = "highlight.css";

static FP: LazyLock<FileProvider> = LazyLock::new(FileProvider::new);

fn source_map_name(build_path: &Path) -> String {
    let name = build_path.file_name().unwrap_or_default();
    format!("{}.map", name.to_string_lossy())
}

impl Asset {
    pub fn build_css(path: &Path, paths: &LuaConfig, mode: BuildMode) -> Result<Self> {
        let relative = path.strip_prefix(&paths.css)?;
        let source_name = relative.to_string_lossy().to_string();
        let mut map = (mode == BuildMode::Optimized && paths.source_maps)
            .then(|| SourceMap::new(&paths.root.to_string_lossy()));

        let mut bundler = Bundler::new(&*FP, map.as_mut(), ParserOptions::default());
        let mut stylesheet = bundler.bundle(path)?;

        if mode == BuildMode::Normal {
            return Ok(Self {
                source_name,
                build_path: relative.to_owned(),
                content: stylesheet.to_css(PrinterOptions::default())?.code,
                source_map: None,
            });
        }

        let mut content = minify::css(&mut stylesheet, &paths.browsers, map.as_mut())?;
        let build_path = digest_filename(relative, &content);
        let source_map = match &mut map {
            Some(map) => {
                content.push_str(&format!(
                    "\n/*# sourceMappingURL={} */",
                    source_map_name(&build_path)
                ));
                Some(map.to_json(None)?)
            }
            None => None,
        };

        Ok(Self {
            source_name,
            build_path,
            content,
            source_map,
        })
    }

    pub fn build_highlight(paths: &LuaConfig, mode: BuildMode) -> Result<Option<Self>> {
        let Some(css) = highlight::stylesheet(&paths.highlight)? else {
            return Ok(None);
        };
        let source_name = HIGHLIGHT_CSS.to_string();
        let relative = Path::new(HIGHLIGHT_CSS);

        if mode == BuildMode::Normal {
            return Ok(Some(Self {
                source_name,
                build_path: relative.to_owned(),
                content: css,
                source_map: None,
            }));
        }

        let mut stylesheet = StyleSheet::parse(&css, ParserOptions::default())
            .map_err(|err| anyhow!("could not parse the highlight theme: {err}"))?;
        let content = minify::css(&mut stylesheet, &paths.browsers, None)?;

        Ok(Some(Self {
            source_name,
            build_path: digest_filename(relative, &content),
            content,
            source_map: None,
        }))
    }

    pub fn build_js(path: &Path, paths: &LuaConfig, mode: BuildMode) -> Result<Self> {
        let source = read_to_string(path)?;
        let relative = path.strip_prefix(&paths.js)?;
        let source_name = relative.to_string_lossy().to_string();

        if mode == BuildMode::Normal {
            return Ok(Self {
                source_name,
                build_path: relative.to_owned(),
                content: source,
                source_map: None,
            });
        }

        let ext = SourceType::from_path(path)?;
        let mapped = paths
            .source_maps
            .then(|| path.strip_prefix(&paths.root).unwrap_or(path));
        let minified = minify::js(&source, Some(ext), mapped)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        let build_path = digest_filename(relative, &source);
        let mut content = minified.code;
        if minified.source_map.is_some() {
            content.push_str(&format!(
                "\n//# sourceMappingURL={}",
                source_map_name(&build_path)
            ));
        }

        Ok(Self {
            source_name,
            build_path,
            content,
            source_map: minified.source_map,
        })
    }

    pub fn source_map_path(&self) -> Option<PathBuf> {
        self.source_map
            .as_ref()
            .map(|_| append_extension(&self.build_path, "map"))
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
