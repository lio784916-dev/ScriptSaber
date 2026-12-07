use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use scriptsaber_core::{Diagnostic, SaberDefinition, open, open_with_parameters};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    AppError, LABEL_LIMIT, editor::single_line, read_json, settings::Adjustments, valid_catalog_id,
};

pub(crate) const STOCK: &str = "builtin/stock";
pub(crate) const DEFAULT_SOURCE: &str = "builtin/compact-prism-core";
pub(crate) const SAMPLE_SOURCE: &[u8] =
    include_bytes!("../../examples/compact-prism-core.scriptsaber");
const BUILTINS: [(&str, &str, &[u8]); 5] = [
    (
        DEFAULT_SOURCE,
        "compact-prism-core.scriptsaber",
        SAMPLE_SOURCE,
    ),
    (
        "builtin/blade-and-grip",
        "blade-and-grip.scriptsaber",
        include_bytes!("../../examples/blade-and-grip.scriptsaber"),
    ),
    (
        "builtin/etched-blade",
        "etched-blade.scriptsaber",
        include_bytes!("../../examples/etched-blade.scriptsaber"),
    ),
    (
        "builtin/etched-saber",
        "etched-saber.scriptsaber",
        include_bytes!("../../examples/etched-saber.scriptsaber"),
    ),
    (
        "builtin/cone-and-rotate",
        "cone-and-rotate.scriptsaber",
        include_bytes!("../../examples/cone-and-rotate.scriptsaber"),
    ),
];

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    #[serde(skip_deserializing)]
    pub title: String,
    #[serde(skip_deserializing)]
    pub author: String,
    #[serde(skip_deserializing)]
    pub content_id: String,
    #[serde(skip_deserializing)]
    pub builtin: bool,
    #[serde(skip)]
    pub invalid: Option<Arc<str>>,
}

impl Entry {
    pub fn external(id: &str, work: &Work) -> Self {
        let mut entry = Self {
            id: id.to_owned(),
            name: id.to_owned(),
            title: String::new(),
            author: String::new(),
            content_id: String::new(),
            builtin: false,
            invalid: None,
        };
        entry.describe(work);
        entry
    }

    pub fn title(&self) -> &str {
        if self.title.is_empty() {
            self.display_name()
        } else {
            &self.title
        }
    }

    /// File name shown in lists; the `.scriptsaber` extension is hidden in any letter case.
    pub fn display_name(&self) -> &str {
        const EXTENSION: &str = ".scriptsaber";
        let name = self.name.as_str();
        name.len()
            .checked_sub(EXTENSION.len())
            .filter(|&stem| stem > 0 && name.is_char_boundary(stem))
            .filter(|&stem| name[stem..].eq_ignore_ascii_case(EXTENSION))
            .map_or(name, |stem| &name[..stem])
    }

    pub fn describe(&mut self, work: &Work) {
        let meta: serde_json::Value = work
            .default
            .metadata_json()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let field = |key: &str| {
            single_line(
                meta.get(key)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default(),
                LABEL_LIMIT,
            )
        };
        self.title = field("title");
        self.author = field("author");
        self.content_id.clone_from(&work.content_id);
        self.invalid = None;
    }
}

pub(crate) struct Work {
    pub source: Box<[u8]>,
    pub default: SaberDefinition,
    pub content_id: String,
}

impl Work {
    pub fn read(bytes: &[u8]) -> Result<Arc<Self>, Diagnostic> {
        let default = open(bytes)?;
        let source = std::str::from_utf8(bytes).expect("validated UTF-8 source");
        let source = source
            .strip_prefix('\u{feff}')
            .unwrap_or(source)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let mut sha = Sha256::new();
        sha.update(source.trim_end_matches('\n'));
        sha.update(b"\n");
        Ok(Arc::new(Self {
            source: Box::from(bytes),
            default,
            content_id: format!("{:x}", sha.finalize()),
        }))
    }

    pub fn adjusted(&self, settings: &Adjustments) -> Result<Option<SaberDefinition>, Diagnostic> {
        if settings.parameters.is_empty() || self.default.parameters().is_empty() {
            return Ok(None);
        }
        let values: Vec<_> = self
            .default
            .parameters()
            .iter()
            .map(|parameter| {
                settings
                    .parameters
                    .get(&parameter.name)
                    .copied()
                    .unwrap_or(parameter.default)
            })
            .collect();
        open_with_parameters(&self.source, &values).map(Some)
    }
}

pub(crate) struct Catalog {
    pub entries: Vec<Entry>,
    pub builtins: Vec<Arc<Work>>,
    pub drafts: HashMap<String, Arc<Work>>,
}

impl Catalog {
    pub fn new() -> Result<Self, AppError> {
        let mut entries = vec![Entry {
            id: STOCK.into(),
            name: "Stock".into(),
            title: String::new(),
            author: String::new(),
            content_id: String::new(),
            builtin: true,
            invalid: None,
        }];
        let mut builtins = Vec::new();
        for (id, name, bytes) in BUILTINS {
            let work = Work::read(bytes).map_err(|_| AppError::Internal)?;
            let mut entry = Entry {
                id: id.into(),
                name: name.into(),
                title: String::new(),
                author: String::new(),
                content_id: String::new(),
                builtin: true,
                invalid: None,
            };
            entry.describe(&work);
            entries.push(entry);
            builtins.push(work);
        }
        Ok(Self {
            entries,
            builtins,
            drafts: HashMap::new(),
        })
    }

    pub fn sync(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        let mut external: Vec<Entry> = read_json(bytes)?;
        let mut ids = HashSet::new();
        if external.len() > 4096 {
            return Err(AppError::InvalidArgument);
        }
        for entry in &mut external {
            entry.name = single_line(&entry.name, LABEL_LIMIT);
            if entry.name.is_empty()
                || !valid_catalog_id(&entry.id)
                || entry.id.starts_with("builtin/")
                || !ids.insert(&entry.id)
            {
                return Err(AppError::InvalidArgument);
            }
        }
        for (id, work) in &self.drafts {
            if let Some(entry) = external.iter_mut().find(|entry| &entry.id == id) {
                entry.describe(work);
            } else {
                external.push(Entry::external(id, work));
            }
        }
        self.entries.truncate(self.builtins.len() + 1);
        self.entries.extend(external);
        Ok(())
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    pub fn work(&self, index: usize) -> Option<Arc<Work>> {
        self.drafts
            .get(&self.entries.get(index)?.id)
            .cloned()
            .or_else(|| self.builtins.get(index.checked_sub(1)?).cloned())
    }
}
