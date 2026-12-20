use std::{
    any::Any,
    io::{self, Read},
    path::Path,
};

use anyhow::{Context, Result, anyhow};
use jiff::{
    Timestamp,
    tz::{Offset, TimeZone},
};
use typst::{
    Feature, Features, Library, LibraryExt, World, WorldExt,
    diag::{FileResult, SourceDiagnostic, Warned},
    foundations::{Bytes, Datetime, Dict, Duration, Label, Selector, Value},
    introspection::{Introspector, MetadataElem},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::{LazyHash, PicoStr},
};
use typst_html::{HtmlDocument, HtmlOptions};
use typst_kit::{
    downloader::Downloader,
    files::{FileStore, FsRoot, SystemFiles},
    packages::SystemPackages,
};

use crate::{build_mode::BuildMode, highlight, lua::LuaStatisk};

#[derive(Clone, Default)]
pub struct TypstInputs(Dict);

impl TypstInputs {
    pub fn new(config: &LuaStatisk, mode: BuildMode) -> Result<Self> {
        let inputs = serde_json::json!({
            "config": config,
            "data": config.data,
            "is_dev": mode == BuildMode::Normal,
        });
        let inputs =
            serde_json::from_value(inputs).context("could not pass the configuration to Typst")?;
        Ok(Self(inputs))
    }
}

struct PackageDownloader;

impl Downloader for PackageDownloader {
    fn stream(&self, _: &dyn Any, url: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
        tracing::info!("downloading {url}");
        let response = ureq::get(url)
            .header("User-Agent", concat!("statisk/", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|err| match err {
                ureq::Error::StatusCode(404) => io::Error::new(io::ErrorKind::NotFound, err),
                err => io::Error::other(err),
            })?;

        let body = response.into_body();
        let length = body.content_length().and_then(|l| usize::try_from(l).ok());
        Ok((length, Box::new(body.into_reader())))
    }
}

pub struct TypstContext {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    source: Source,
    files: FileStore<SystemFiles>,
}

impl TypstContext {
    fn new(input: &str, source: &Path, root: &Path, inputs: &TypstInputs) -> Result<Self> {
        let mut library = Library::builder()
            .with_inputs(inputs.0.clone())
            .with_features(Features::from_iter(vec![Feature::Html]))
            .build();
        highlight::install(&mut library);

        let vpath = VirtualPath::virtualize(root, source)
            .map_err(|err| anyhow!("{err}"))
            .with_context(|| format!("{} is not inside {}", source.display(), root.display()))?;
        let id = RootedPath::new(VirtualRoot::Project, vpath).intern();
        let packages = SystemPackages::new(PackageDownloader);
        let files = SystemFiles::new(FsRoot::new(root.to_path_buf()), packages);

        Ok(TypstContext {
            library: LazyHash::new(library),
            book: LazyHash::new(FontBook::new()),
            source: Source::new(id, input.into()),
            files: FileStore::new(files),
        })
    }
}

impl World for TypstContext {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            self.files.source(id)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.source.id() {
            Ok(Bytes::from_string(self.source.text().to_string()))
        } else {
            self.files.file(id)
        }
    }

    fn font(&self, _index: usize) -> Option<Font> {
        None
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let zone = match offset {
            None => TimeZone::system(),
            Some(offset) => {
                let seconds = offset.seconds().trunc();
                if !seconds.is_finite() || seconds.abs() > f64::from(i32::MAX) {
                    return None;
                }
                #[allow(clippy::cast_possible_truncation)]
                Offset::from_seconds(seconds as i32).ok()?.to_time_zone()
            }
        };

        let date = Timestamp::now().to_zoned_datetime(zone).date();
        Datetime::from_ymd(
            date.year().into(),
            date.month().try_into().ok()?,
            date.day().try_into().ok()?,
        )
    }
}

pub struct TypstPage {
    pub frontmatter: Value,
    pub html: String,
}

fn describe(world: &TypstContext, source: &Path, diagnostic: &SourceDiagnostic) -> String {
    let location = diagnostic.span.id().and_then(|id| {
        let range = world.range(diagnostic.span)?;
        let (line, column) = world
            .source(id)
            .ok()?
            .lines()
            .byte_to_line_column(range.start)?;
        let file = if id == world.main() {
            source.file_name()?.to_string_lossy().to_string()
        } else {
            id.vpath().get_without_slash().to_string()
        };
        Some(format!("{file}:{}:{}: ", line + 1, column + 1))
    });

    let mut description = format!("{}{}", location.unwrap_or_default(), diagnostic.message);
    for hint in &diagnostic.hints {
        description.push_str("\n  hint: ");
        description.push_str(&hint.v);
    }
    description
}

fn describe_all(world: &TypstContext, source: &Path, diagnostics: &[SourceDiagnostic]) -> String {
    let descriptions: Vec<String> = diagnostics
        .iter()
        .map(|diagnostic| describe(world, source, diagnostic))
        .collect();
    descriptions.join("\n")
}

pub fn compile_typst(
    input: &str,
    source: &Path,
    root: &Path,
    inputs: &TypstInputs,
) -> Result<TypstPage> {
    let world = TypstContext::new(input, source, root, inputs)?;
    let Warned { output, warnings } = typst::compile::<HtmlDocument>(&world);

    for warning in warnings {
        if !warning.message.contains("html export") {
            tracing::warn!("{}", describe(&world, source, &warning));
        }
    }

    let doc = output.map_err(|errs| anyhow!("{}", describe_all(&world, source, &errs)))?;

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
    let frontmatter = plain_dates(frontmatter);

    let result = typst_html::html(&doc, &HtmlOptions::default())
        .map_err(|errs| anyhow!("{}", describe_all(&world, source, &errs)))?;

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

fn plain_dates(value: Value) -> Value {
    match value {
        Value::Datetime(datetime) => Value::Str(iso_8601(&datetime).into()),
        Value::Array(array) => Value::Array(array.into_iter().map(plain_dates).collect()),
        Value::Dict(dict) => Value::Dict(
            dict.into_iter()
                .map(|(key, value)| (key, plain_dates(value)))
                .collect(),
        ),
        other => other,
    }
}

fn iso_8601(datetime: &Datetime) -> String {
    let date = datetime.year().map(|year| {
        format!(
            "{year:04}-{:02}-{:02}",
            datetime.month().unwrap_or(1),
            datetime.day().unwrap_or(1)
        )
    });
    let time = datetime.hour().map(|hour| {
        format!(
            "{hour:02}:{:02}:{:02}",
            datetime.minute().unwrap_or(0),
            datetime.second().unwrap_or(0)
        )
    });

    match (date, time) {
        (Some(date), Some(time)) => format!("{date}T{time}"),
        (Some(date), None) => date,
        (None, Some(time)) => time,
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{TypstInputs, compile_typst};

    #[test]
    fn errors_name_the_file_line_and_column() {
        let source = "#metadata((title: \"A\")) <frontmatter>\n\n#missing";
        let root = Path::new("/site/content");
        let error = compile_typst(
            source,
            &root.join("pages/a.typ"),
            root,
            &TypstInputs::default(),
        )
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "a.typ:3:2: unknown variable: missing");
    }
}
