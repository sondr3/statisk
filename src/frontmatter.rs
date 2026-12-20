use anyhow::{Context, Result, anyhow};
use jiff::civil::Date;
use minijinja::{Value, context, value::Serde};
use serde::{Deserialize, Serialize};

pub type Extra = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Frontmatter {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub layout: Option<String>,
    pub last_modified: Option<Date>,
    pub created: Option<Date>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub extra: Extra,
}

fn to_json(value: toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(s) => s.into(),
        toml::Value::Integer(i) => i.into(),
        toml::Value::Float(f) => f.into(),
        toml::Value::Boolean(b) => b.into(),
        toml::Value::Datetime(d) => d.to_string().into(),
        toml::Value::Array(a) => a.into_iter().map(to_json).collect(),
        toml::Value::Table(t) => t.into_iter().map(|(k, v)| (k, to_json(v))).collect(),
    }
}

fn describe(
    frontmatter: &serde_json::Value,
    err: &serde_path_to_error::Error<serde_json::Error>,
) -> anyhow::Error {
    let field = err.path().to_string();
    let reason = err.inner().to_string();
    let reason = reason.split(", expected one of").next().unwrap_or(&reason);

    match field.as_str() {
        "." => anyhow!("invalid frontmatter: {reason}"),
        "created" | "last_modified" => {
            let got = frontmatter.get(&field).map_or_default(ToString::to_string);
            anyhow!("`{field}` must be a date like 2026-01-05, got {got}")
        }
        _ => anyhow!("invalid frontmatter field `{field}`: {reason}"),
    }
}

impl Frontmatter {
    pub fn empty() -> Self {
        Frontmatter {
            title: String::new(),
            subtitle: None,
            description: None,
            slug: None,
            layout: None,
            last_modified: None,
            created: None,
            draft: false,
            extra: Extra::new(),
        }
    }

    pub fn deserialize(input: &str) -> Result<Self> {
        let table: toml::Table = toml::from_str(input).context("Could not parse frontmatter")?;
        Self::from_json(to_json(toml::Value::Table(table)))
    }

    pub fn from_json(value: serde_json::Value) -> Result<Self> {
        serde_path_to_error::deserialize(&value).map_err(|err| describe(&value, &err))
    }

    pub fn url(&self, stem: &str) -> String {
        let url = self.slug.as_ref().map_or(stem, |s| s).to_string();
        format!("{url}/")
    }

    pub fn to_context(&self) -> Value {
        context! {
            title => &self.title,
            subtitle => &self.subtitle,
            description => &self.description,
            slug => &self.slug,
            last_modified => Serde(&self.last_modified),
            created => Serde(&self.created),
            draft => self.draft,
            extra => Serde(&self.extra)
        }
    }
}
