use anyhow::{Context, Result};
use jiff::civil::Date;
use minijinja::{Value, context, value::Serde};
use serde::{Deserialize, Deserializer, Serialize};

use crate::utils::toml_date_jiff_serde;

pub type Extra = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Frontmatter {
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub slug: Option<String>,
    pub layout: Option<String>,
    #[serde(with = "toml_date_jiff_serde", default)]
    pub last_modified: Option<Date>,
    #[serde(with = "toml_date_jiff_serde", default)]
    pub created: Option<Date>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default, deserialize_with = "deserialize_extra")]
    pub extra: Extra,
}

fn deserialize_extra<'de, D>(deserializer: D) -> Result<Extra, D::Error>
where
    D: Deserializer<'de>,
{
    let table = toml::Table::deserialize(deserializer)?;
    Ok(table.into_iter().map(|(k, v)| (k, to_json(v))).collect())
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
        toml::from_str(input).context("Could not parse frontmatter")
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
