//! What a baker's sources are, from the file that describes them (a `.ron` in `packaging/inputs/`): each
//! one's name, licence and credit, what its folders hold, and what else there is to say of its files.
//!
//! ```text
//! [
//!     (
//!         name: "as the list of files gives it",
//!         licence: "...",
//!         credit: "...",
//!         folders: [("ground", "region/folder")],
//!         says: [("key", "...")],
//!     ),
//! ]
//! ```
//!
//! What a baker takes at all ([`Takes`]) is the baker's own to say: the licences, the roles a
//! folder can have with what a file in it is, and the other keys it reads. Everything else is a
//! fault.

use crate::Form;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// What a baker takes.
#[derive(Clone, Copy, Debug)]
pub struct Takes<'a> {
    /// The licences it takes a source under.
    pub licences: &'a [&'a str],
    /// What a folder can be to it, and the form of a file there.
    pub roles: &'a [(&'a str, Form)],
    /// What else a description may say of a source.
    pub keys: &'a [&'a str],
    /// The text that goes out with what it bakes, in which every source's credit stands.
    pub credits: &'a str,
}

/// A folder of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// What it is to the baker.
    pub role: String,
    /// From the input folder, with `/`.
    pub path: String,
    pub form: Form,
}

/// A source as it is described.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub licence: String,
    credit: String,
    pub folders: Vec<Folder>,
    says: BTreeMap<String, String>,
}

impl Source {
    /// What its description says under this key.
    pub fn says(&self, key: &str) -> Option<&str> {
        self.says.get(key).map(String::as_str)
    }
}

/// The words of a text, one blank between them.
fn words(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A source as the file writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    name: String,
    licence: String,
    credit: String,
    /// The role and the path.
    folders: Vec<(String, String)>,
    /// The key and what it says.
    says: Vec<(String, String)>,
}

/// The sources a text describes, in its order, or every fault in it.
pub fn sources(text: &str, takes: &Takes) -> Result<Vec<Source>, Vec<String>> {
    let written: Vec<Written> = ron::from_str(text).map_err(|e| vec![format!("the sources' description: {e}")])?;
    let (mut out, mut faults): (Vec<Source>, Vec<String>) = Default::default();
    for w in written {
        let name = w.name;
        if name.is_empty() || name != words(&name) {
            faults.push(format!("'{name}': no name for a source"));
        }
        if out.iter().any(|s| s.name == name) {
            faults.push(format!("{name}: described twice"));
        }
        let mut s = Source { name: name.clone(), licence: w.licence, credit: w.credit, folders: Vec::new(), says: BTreeMap::new() };
        for (role, path) in w.folders {
            if path.split('/').any(|p| p.is_empty() || p == "." || p == "..") || path.contains('\\') {
                faults.push(format!("{name}: {path}: not a folder of the input folder"));
            }
            match takes.roles.iter().find(|r| r.0 == role) {
                Some((_, form)) => s.folders.push(Folder { role, path, form: *form }),
                None => faults.push(format!("{name}: {role}: not a kind of folder this baker knows")),
            }
        }
        for (key, value) in w.says {
            if !takes.keys.contains(&key.as_str()) {
                faults.push(format!("{name}: {key}: not a word this baker knows"));
            } else if s.says.insert(key.clone(), value).is_some() {
                faults.push(format!("{name}: {key}: said twice"));
            }
        }
        out.push(s);
    }
    let credits = words(takes.credits);
    let mut folders = BTreeSet::new();
    for s in &out {
        let name = &s.name;
        if !takes.licences.contains(&s.licence.as_str()) {
            faults.push(format!("{name}: under '{}', where this baker takes {}", s.licence, takes.licences.join(", ")));
        }
        let credit = words(&s.credit);
        if credit.is_empty() || !credits.contains(&credit) {
            faults.push(format!("{name}: its credit does not stand in the licence of what is baked: {credit}"));
        }
        if s.folders.is_empty() {
            faults.push(format!("{name}: no folder"));
        }
        for f in s.folders.iter().filter(|f| !folders.insert(&f.path)) {
            faults.push(format!("{}: described twice", f.path));
        }
    }
    if out.is_empty() {
        faults.push("the sources' description names no source".into());
    }
    if faults.is_empty() {
        Ok(out)
    } else {
        Err(faults)
    }
}
