//! What a baker's sources are, from the text that describes them (`packaging/inputs/`,
//! `*-sources.txt`): each one's name, licence and credit, what its folders hold, and what its
//! files leave out.
//!
//! ```text
//! # words
//! [Name as the list of files gives it]
//! licence = ...
//! credit = ...
//! ground = region/folder
//! ```
//!
//! What a baker takes at all ([`Takes`]) is the baker's own to say: the licences, the roles a
//! folder can have with what a file in it is, and the other keys it reads. Everything else is a
//! fault.

use crate::Form;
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

/// The sources a text describes, in its order, or every fault in it.
pub fn sources(text: &str, takes: &Takes) -> Result<Vec<Source>, Vec<String>> {
    let (mut out, mut faults): (Vec<Source>, Vec<String>) = Default::default();
    for (n, l) in text.lines().enumerate().map(|(n, l)| (n + 1, l.trim())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#')) {
        if let Some(name) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if name.is_empty() || name != words(name) {
                faults.push(format!("the sources' description, line {n}: no name: {l}"));
            }
            if out.iter().any(|s| s.name == name) {
                faults.push(format!("{name}: described twice"));
            }
            out.push(Source { name: name.into(), licence: String::new(), folders: Vec::new(), says: BTreeMap::new() });
            continue;
        }
        let Some((key, value)) = l.split_once('=').map(|(k, v)| (k.trim(), v.trim())).filter(|(_, v)| !v.is_empty()) else {
            faults.push(format!("the sources' description, line {n}: neither [a source] nor key = value: {l}"));
            continue;
        };
        let Some(s) = out.last_mut() else {
            faults.push(format!("the sources' description, line {n}: before the first [source]: {l}"));
            continue;
        };
        if let Some((role, form)) = takes.roles.iter().find(|r| r.0 == key) {
            if value.split('/').any(|p| p.is_empty() || p == "." || p == "..") || value.contains('\\') {
                faults.push(format!("{}: {key} = {value}: not a folder of the input folder", s.name));
            }
            s.folders.push(Folder { role: role.to_string(), path: value.into(), form: *form });
        } else if key == "licence" && s.licence.is_empty() {
            s.licence = value.into();
        } else if key == "licence" || s.says.contains_key(key) {
            faults.push(format!("{}: {key}: said twice", s.name));
        } else if key == "credit" || takes.keys.contains(&key) {
            s.says.insert(key.into(), value.into());
        } else {
            faults.push(format!("{}: {key}: not a word this baker knows", s.name));
        }
    }
    let credits = words(takes.credits);
    let mut folders = BTreeSet::new();
    for s in &out {
        let name = &s.name;
        if !takes.licences.contains(&s.licence.as_str()) {
            faults.push(format!("{name}: under '{}', where this baker takes {}", s.licence, takes.licences.join(", ")));
        }
        match s.says("credit") {
            None => faults.push(format!("{name}: no credit")),
            Some(c) if !credits.contains(&words(c)) => faults.push(format!("{name}: its credit does not stand in the licence of what is baked: {c}")),
            Some(_) => {}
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
