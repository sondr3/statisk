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

pub struct TypstPage {
    pub frontmatter: Value,
    pub html: String,
}

fn sibling_partials(source: &Path) -> Result<HashMap<FileId, FileEntry>> {
    let mut files = HashMap::new();

    if let Some(dir) = source.parent()
        && let Ok(entries) = fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();

            if let Some(filename) = path.file_name().and_then(|n| n.to_str())
                && filename.starts_with('_')
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("typ"))
                && let Ok(bytes) = fs::read(&path)
            {
                let vpath = VirtualPath::new(filename)?;
                let file_id = FileId::new(RootedPath::new(VirtualRoot::Project, vpath));

                files.insert(file_id, FileEntry::new(bytes));
            }
        }
    }

    Ok(files)
}

pub fn compile_typst(input: &str, source: &Path) -> Result<TypstPage> {
    let world = TypstContext::new(input, sibling_partials(source)?);
    let Warned { output, warnings } = typst::compile::<HtmlDocument>(&world);

    for warning in warnings {
        if !warning.message.contains("html export") {
            eprintln!("Warning: {warning:?}");
        }
    }

    let doc = output.map_err(|errs| anyhow!("failed to compile Typst document: {errs:?}"))?;

    let label = Label::new(PicoStr::intern("frontmatter"))
        .ok_or_else(|| anyhow!("could not intern frontmatter label"))?;
    let frontmatter = doc
        .introspector()
        .query_first(&Selector::Label(label))
        .ok_or_else(|| anyhow!("missing frontmatter"))?
        .to_packed::<MetadataElem>()
        .ok_or_else(|| anyhow!("not a metadata element"))?
        .value
        .clone();

    let result = typst_html::html(&doc, &HtmlOptions::default())
        .map_err(|errs| anyhow!("failed to render Typst document: {errs:?}"))?;

    let start = result
        .find("<body>")
        .ok_or_else(|| anyhow!("no <body> in Typst output"))?;
    let end = result
        .rfind("</body>")
        .ok_or_else(|| anyhow!("no </body> in Typst output"))?;

    Ok(TypstPage {
        frontmatter,
        html: result[start + 6..end].to_string(),
    })
}
