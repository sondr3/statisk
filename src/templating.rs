use std::{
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
    value::{Enumerator, Object, ObjectRepr},
};
use minijinja_autoreload::AutoReloader;
use minijinja_contrib::add_to_environment;

use crate::{
    build_mode::BuildMode,
    content::PageSummary,
    lua::LuaStatisk,
    site::Site,
    utils::{filename, find_files, is_file, unprefixed_parent},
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

    let path = asset.get_attr("build_path").ok()?;
    let filename = filename(path.to_string());
    Some(filename.into())
}

#[derive(Debug)]
pub struct Template {
    pub content: String,
}

#[derive(Debug, Eq, PartialEq, Hash)]
pub struct TemplatePath(pub Option<String>, pub String);

pub struct Templates {
    pub environment: AutoReloader,
    pub templates: AHashMap<TemplatePath, Template>,
}

#[derive(Debug)]
pub struct TrackedPages {
    pages: Vec<Value>,
    used: Arc<AtomicBool>,
}

impl TrackedPages {
    pub fn wrap(pages: &[PageSummary]) -> (Value, Arc<AtomicBool>) {
        let used = Arc::new(AtomicBool::new(false));
        let tracked = TrackedPages {
            pages: pages.iter().map(Value::from_serialize).collect(),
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

pub fn create_base_context(
    mode: BuildMode,
    config: &LuaStatisk,
    site: &Site,
    pages: &Value,
) -> Value {
    context! {
        mode => mode,
        is_dev => matches!(mode, BuildMode::Normal),
        assets => site.assets,
        config => config,
        pages => pages,
    }
}

impl Templates {
    pub fn new(root: &Path) -> Result<Self> {
        let template_path = root.to_path_buf();
        let env = AutoReloader::new(move |notifier| {
            let mut env = Environment::new();
            env.set_loader(path_loader(&template_path));
            add_to_environment(&mut env);
            env.add_function("get_asset", get_asset);

            env.set_trim_blocks(true);
            env.set_lstrip_blocks(true);

            notifier.set_fast_reload(true);

            notifier.watch_path(&template_path, true);
            Ok(env)
        });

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
            let template = Template { content };
            self.templates.insert(tmpl_path, template);
        }

        Ok(())
    }

    pub fn render_template(&self, path: &TemplatePath, context: Value) -> Result<String> {
        let template = self
            .templates
            .get(path)
            .ok_or_else(|| anyhow!("Could not find template"))?;

        let env = self.environment.acquire_env()?;
        let template = env.template_from_str(&template.content)?;
        template.render(context).context("Could not render")
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, sync::atomic::Ordering};

    use minijinja::{Environment, context};

    use super::{TrackedPages, is_page, is_partial, is_template};

    fn reads_pages(source: &str) -> bool {
        let (pages, used) = TrackedPages::wrap(&[]);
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
