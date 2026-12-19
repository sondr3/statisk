use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Result, anyhow};
use typst::{
    Feature, Features, Library, LibraryExt, World,
    diag::{FileError, FileResult, Warned},
    foundations::{Bytes, Datetime, Duration, Label, Selector, Value},
    introspection::{Introspector, MetadataElem},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::{LazyHash, PicoStr},
};
use typst_html::{HtmlDocument, HtmlOptions};

#[derive(Clone, Debug)]
struct FileEntry {
    bytes: Bytes,
    source: Option<Source>,
}

impl FileEntry {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Bytes::new(bytes),
            source: None,
        }
    }

    fn source(&mut self, id: FileId) -> FileResult<Source> {
        let source = if let Some(source) = &self.source {
            source
        } else {
            let contents = std::str::from_utf8(&self.bytes).map_err(|_| FileError::InvalidUtf8)?;
            let contents = contents.trim_start_matches('\u{feff}');
            let source = Source::new(id, contents.into());
            self.source.insert(source)
        };
        Ok(source.clone())
    }
}

pub struct TypstContext {
    library: LazyHash<Library>,
    source: Source,
    files: HashMap<FileId, FileEntry>,
}

impl TypstContext {
    fn new(source: &str, files: HashMap<FileId, FileEntry>) -> TypstContext {
        let library = Library::builder()
            .with_features(Features::from_iter(vec![Feature::Html]))
            .build();

        TypstContext {
            library: LazyHash::new(library),
            source: Source::detached(source),
            files,
        }
    }

    fn sandbox_file(&self, id: FileId) -> FileResult<&FileEntry> {
        if let Some(entry) = self.files.get(&id) {
            Ok(entry)
        } else {
            Err(FileError::NotFound(PathBuf::from(
                id.vpath().get_without_slash(),
            )))
        }
    }
}

impl World for TypstContext {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        unimplemented!("Not used for HTML rendering")
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            self.sandbox_file(id)?.clone().source(id)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.sandbox_file(id).map(|file| file.bytes.clone())
    }

    fn font(&self, _index: usize) -> Option<Font> {
        None
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

pub fn typst_frontmatter(input: &str, source: &Path) -> Result<Value> {
    // Load all _*.typ files from the source directory
    let mut files = HashMap::new();

    if let Some(dir) = source.parent()
        && let Ok(entries) = fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();

            // Check if file starts with _ and ends with .typ
            if let Some(filename) = path.file_name().and_then(|n| n.to_str())
                && filename.starts_with('_')
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("typ"))
            {
                // Read file contents
                if let Ok(bytes) = fs::read(&path) {
                    // Create a virtual path relative to the source directory
                    let vpath = VirtualPath::new(filename)?;
                    let file_id = FileId::new(RootedPath::new(VirtualRoot::Project, vpath));

                    files.insert(file_id, FileEntry::new(bytes));
                }
            }
        }
    }

    let world = TypstContext::new(input, files);
    let doc = typst::compile::<HtmlDocument>(&world)
        .output
        .map_err(|errs| anyhow!("failed to compile Typst document: {errs:?}"))?;

    let label = Label::new(PicoStr::intern("frontmatter"))
        .ok_or_else(|| anyhow!("could not intern frontmatter label"))?;
    let selector = Selector::Label(label);
    let elem = doc
        .introspector()
        .query_first(&selector)
        .ok_or_else(|| anyhow!("missing frontmatter"))?;

    let value = elem
        .to_packed::<MetadataElem>()
        .ok_or_else(|| anyhow!("not a metadata element"))?
        .value
        .clone();

    Ok(value)
}

pub fn render_typst(input: &str, source: &Path) -> Result<String> {
    // Load all _*.typ files from the source directory
    let mut files = HashMap::new();

    if let Some(dir) = source.parent()
        && let Ok(entries) = fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();

            // Check if file starts with _ and ends with .typ
            if let Some(filename) = path.file_name().and_then(|n| n.to_str())
                && filename.starts_with('_')
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("typ"))
            {
                // Read file contents
                if let Ok(bytes) = fs::read(&path) {
                    // Create a virtual path relative to the source directory
                    let vpath = VirtualPath::new(filename)?;
                    let file_id = FileId::new(RootedPath::new(VirtualRoot::Project, vpath));

                    files.insert(file_id, FileEntry::new(bytes));
                }
            }
        }
    }

    let world = TypstContext::new(input, files);
    let Warned { output, warnings } = typst::compile::<HtmlDocument>(&world);

    for warning in warnings {
        if !warning.message.contains("html export") {
            eprintln!("Warning: {warning:?}");
        }
    }

    let output = match output {
        Ok(output) => output,
        Err(err) => anyhow::bail!("Failed to compile Typst document: {err:?}"),
    };

    let result = match typst_html::html(&output, &HtmlOptions::default()) {
        Ok(res) => res,
        Err(err) => anyhow::bail!("Failed to render Typst document: {err:?}"),
    };

    let start = result
        .find("<body>")
        .ok_or_else(|| anyhow!("no <body> in Typst output"))?;
    let end = result
        .rfind("</body>")
        .ok_or_else(|| anyhow!("no </body> in Typst output"))?;

    let result = result[start + 6..end].to_string();
    Ok(result)
}
