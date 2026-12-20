use std::{
    fmt,
    fs::read_to_string,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use ahash::AHashMap;
use anyhow::{Context, Result, anyhow};
use minijinja::{
    Environment, State, Value, context, path_loader,
    syntax::SyntaxConfig,
    value::{Enumerator, Object, ObjectRepr, Serde},
};
use minijinja_contrib::add_to_environment;

use crate::{
    build_mode::BuildMode,
    lua::LuaStatisk,
    site::Site,
    utils::{find_files, is_file, slugify, unprefixed_parent},
};

pub fn is_page(path: &Path) -> bool {
    !is_template(path) && !is_partial(path)
}

pub fn is_partial(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|f| f.to_str().is_some_and(|p| p.starts_with('_')))
}

pub fn is_template(path: &Path) -> bool {
    path.file_stem().is_some_and(|f| {
        f.to_str()
            .is_some_and(|p| p.starts_with('[') && p.ends_with(']'))
    })
}

fn get_asset(state: &State, name: &str) -> Option<Value> {
    let assets = state.lookup("assets")?;
    let asset = assets.try_iter().ok()?.find(|asset| {
        asset
            .get_attr("source_name")
            .is_ok_and(|n| n.as_str() == Some(name))
    })?;

    asset.get_attr("build_path").ok()
}

#[derive(Debug)]
pub struct Template {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Eq, PartialEq, Hash)]
pub struct TemplatePath(pub Option<String>, pub String);

impl fmt::Display for TemplatePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(dir) => write!(f, "{dir}/[{}].html", self.1),
            None => write!(f, "[{}].html", self.1),
        }
    }
}

pub struct Templates {
    pub environment: Environment<'static>,
    pub templates: AHashMap<TemplatePath, Template>,
}

#[derive(Debug)]
pub struct TrackedPages {
    pages: Arc<Vec<Value>>,
    used: Arc<AtomicBool>,
}

impl TrackedPages {
    pub fn wrap(pages: Arc<Vec<Value>>) -> (Value, Arc<AtomicBool>) {
        let used = Arc::new(AtomicBool::new(false));
        let tracked = TrackedPages {
            pages,
            used: used.clone(),
        };
        (Value::from_object(tracked), used)
    }
}

impl Object for TrackedPages {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Seq
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        self.used.store(true, Ordering::Relaxed);
        self.pages.get(key.as_usize()?).cloned()
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        self.used.store(true, Ordering::Relaxed);
        Enumerator::Seq(self.pages.len())
    }
}

pub fn create_base_context(mode: BuildMode, config: &LuaStatisk, site: &Site) -> Value {
    context! {
        mode => Serde(mode),
        is_dev => matches!(mode, BuildMode::Normal),
        assets => Serde(&site.assets),
        config => Serde(config),
        data => Serde(&config.data),
    }
}

impl Templates {
    pub fn new(root: &Path) -> Result<Self> {
        let mut env = Environment::new();
        env.set_loader(path_loader(root));
        add_to_environment(&mut env);
        env.add_function("get_asset", get_asset);
        env.add_filter("slug", |input: &str| slugify(input));

        env.set_syntax(
            SyntaxConfig::builder()
                .trim_blocks(true)
                .lstrip_blocks(true)
                .build()?,
        );

        let mut templates = Templates {
            environment: env,
            templates: AHashMap::new(),
        };

        for file in find_files(root, is_file) {
            templates.add_template(&file, root)?;
        }

        Ok(templates)
    }

    pub fn reload(&mut self, root: &Path) -> Result<()> {
        self.templates.clear();
        for file in find_files(root, is_file) {
            self.add_template(&file, root)?;
        }

        Ok(())
    }

    pub fn add_template(&mut self, path: &Path, root: &Path) -> Result<()> {
        let name = path
            .file_stem()
            .ok_or(anyhow!("No file name"))?
            .to_string_lossy()
            .replace(['[', ']'], "");

        let dir = unprefixed_parent(path, root);

        let content = read_to_string(path).context("could not read file")?;
        let tmpl_path = TemplatePath(dir, name);

        if is_template(path) {
            let name = path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string();
            let template = Template { name, content };
            self.templates.insert(tmpl_path, template);
        }

        Ok(())
    }

    pub fn render_template(&self, path: &TemplatePath, context: Value) -> Result<String> {
        let template = self
            .templates
            .get(path)
            .ok_or_else(|| anyhow!("could not find the layout {path}"))?;

        self.render_named(&template.name, &template.content, context)
    }

    pub fn render_named(&self, name: &str, source: &str, context: Value) -> Result<String> {
        let template = self.environment.template_from_named_str(name, source)?;
        template
            .render(context)
            .with_context(|| format!("Could not render {name}"))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        sync::{Arc, atomic::Ordering},
    };

    use minijinja::{Environment, Value, context};

    use super::{Templates, TrackedPages, is_page, is_partial, is_template};

    fn reads_pages(source: &str) -> bool {
        let (pages, used) = TrackedPages::wrap(Arc::default());
        Environment::new()
            .render_str(source, context! { pages => pages, other => 1 })
            .unwrap();
        used.load(Ordering::Relaxed)
    }

    #[test]
    fn tracked_pages_notice_every_kind_of_read() {
        assert!(!reads_pages("{{ other }}"));
        assert!(!reads_pages("{% set copy = pages %}{{ other }}"));
        assert!(reads_pages("{% for page in pages %}{% endfor %}"));
        assert!(reads_pages("{% if pages %}yes{% endif %}"));
        assert!(reads_pages("{{ pages | length }}"));
        assert!(reads_pages("{{ pages[0] }}"));
        assert!(reads_pages("{{ pages }}"));
    }

    #[test]
    fn templates_escape_by_extension() {
        let scratch = tempfile::tempdir().unwrap();
        let templates = Templates::new(scratch.path()).unwrap();
        let context = || {
            context! {
                text => "Tom & Jerry",
                html => Value::from_safe_string("<b>bold</b>".to_string()),
            }
        };

        for (name, expected) in [
            ("index.html", "Tom &amp; Jerry <b>bold</b>"),
            ("sitemap.xml", "Tom &amp; Jerry <b>bold</b>"),
            ("robots.txt", "Tom & Jerry <b>bold</b>"),
        ] {
            let output = templates
                .render_named(name, "{{ text }} {{ html }}", context())
                .unwrap();
            assert_eq!(output, expected, "{name}");
        }
    }

    #[test]
    fn files_are_pages_partials_or_templates() {
        for (path, page, partial, template) in [
            ("index.html", true, false, false),
            ("sitemap.xml", true, false, false),
            ("_base.html", false, true, false),
            ("pages/[page].html", false, false, true),
        ] {
            let path = Path::new(path);
            assert_eq!(
                (is_page(path), is_partial(path), is_template(path)),
                (page, partial, template),
                "{}",
                path.display()
            );
        }
    }
}
