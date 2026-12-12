use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use scriptsaber_lang::{Diagnostic, open};
use scriptsaber_model::SaberDefinition;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::builtin_examples;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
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
    pub fn external(id: &str, work: &Work, label: fn(&str) -> String) -> Self {
        let mut entry = Self {
            id: id.to_owned(),
            name: id.to_owned(),
            title: String::new(),
            author: String::new(),
            content_id: String::new(),
            builtin: false,
            invalid: None,
        };
        entry.describe(work, label);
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

    pub fn describe(&mut self, work: &Work, label: fn(&str) -> String) {
        let meta: serde_json::Value = work
            .definition
            .metadata_json()
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let field = |key: &str| {
            label(
                meta.get(key)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default(),
            )
        };
        self.title = field("title");
        self.author = field("author");
        self.content_id.clone_from(&work.content_id);
        self.invalid = None;
    }
}

pub struct Work {
    pub source: Box<[u8]>,
    pub definition: SaberDefinition,
    pub content_id: String,
}

impl Work {
    pub fn read(bytes: &[u8]) -> Result<Arc<Self>, Diagnostic> {
        let definition = open(bytes)?;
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
            definition,
            content_id: format!("{:x}", sha.finalize()),
        }))
    }
}

pub struct Catalog {
    pub entries: Vec<Entry>,
    builtins: Vec<Arc<Work>>,
    pub sources: HashMap<String, Arc<Work>>,
}

#[derive(Debug)]
pub struct InvalidCatalog;

impl Catalog {
    pub fn new(label: fn(&str) -> String) -> Result<Self, Diagnostic> {
        let mut entries = Vec::new();
        let mut builtins = Vec::new();
        for example in builtin_examples() {
            let work = Work::read(example.source.as_bytes())?;
            let mut entry = Entry::external(&example.id(), &work, label);
            entry.name = example.filename();
            entry.builtin = true;
            entries.push(entry);
            builtins.push(work);
        }
        Ok(Self {
            entries,
            builtins,
            sources: HashMap::new(),
        })
    }

    pub fn sync(
        &mut self,
        mut external: Vec<Entry>,
        label: fn(&str) -> String,
    ) -> Result<(), InvalidCatalog> {
        let mut ids = HashSet::new();
        if external.len() > scriptsaber_abi::MAX_CATALOG_ENTRIES {
            return Err(InvalidCatalog);
        }
        for entry in &mut external {
            entry.name = label(&entry.name);
            if entry.name.is_empty()
                || !valid_catalog_id(&entry.id)
                || entry.id.starts_with("builtin/")
                || !ids.insert(&entry.id)
            {
                return Err(InvalidCatalog);
            }
        }
        self.sources.retain(|id, _| ids.contains(id));
        for entry in &mut external {
            if let Some(work) = self.sources.get(&entry.id) {
                entry.describe(work, label);
            }
        }
        self.entries.truncate(self.builtins.len());
        self.entries.extend(external);
        Ok(())
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == id)
    }

    pub fn work(&self, index: usize) -> Option<Arc<Work>> {
        self.sources
            .get(&self.entries.get(index)?.id)
            .cloned()
            .or_else(|| self.builtins.get(index).cloned())
    }
}

pub fn valid_catalog_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= scriptsaber_abi::MAX_ID_BYTES as usize
        && !id.chars().any(char::is_control)
}
