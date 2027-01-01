//! Data files read with their mistakes named: a field missing, of the wrong kind or out
//! of range is refused with the file's name, the line [1-based] and the field's path
//! (`checkpoints[2].line`), so a file edited by hand says where it is wrong. The one way
//! the game reads its data files (`challenge_file` and the devices' files now; setups to
//! follow).

use serde_json::{Map, Value};

/// A part of a field's path in the file.
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Key(String),
    Idx(usize),
}

/// A file refused: its name, the line [1-based] and the field, and what is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct FileError {
    pub file: String,
    pub line: usize,
    pub field: String,
    pub what: String,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}:{}: {}", self.file, self.line, self.what)
        } else {
            write!(
                f,
                "{}:{}: {}: {}",
                self.file, self.line, self.field, self.what
            )
        }
    }
}

/// A file's text read as JSON, or refused with the line where it stops being JSON.
pub fn parse(file: &str, text: &str) -> Result<Value, FileError> {
    serde_json::from_str(text).map_err(|e| FileError {
        file: file.to_string(),
        line: e.line(),
        field: String::new(),
        what: format!("not JSON: {e}"),
    })
}

/// Round to 6 significant digits (hides float noise in values written or reported).
pub fn sig(x: f64) -> f64 {
    digits(x, 6)
}

/// Round to `n` significant digits.
pub fn digits(x: f64, n: i32) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let d = n - 1 - x.abs().log10().floor() as i32;
    let k = 10f64.powi(d);
    (x * k).round() / k
}

/// A field's path from how it is written (`legs[0].osm_ways`).
pub fn path(s: &str) -> Vec<Seg> {
    let mut out = Vec::new();
    for part in s.split('.').filter(|p| !p.is_empty()) {
        let mut it = part.split('[');
        if let Some(k) = it.next().filter(|k| !k.is_empty()) {
            out.push(key(k));
        }
        out.extend(
            it.filter_map(|i| i.trim_end_matches(']').parse().ok())
                .map(Seg::Idx),
        );
    }
    out
}

/// Where a file's fields are read from: its name and text, for the errors.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    pub file: &'a str,
    pub text: &'a str,
}

/// A field's name as a part of its path.
pub fn key(k: &str) -> Seg {
    Seg::Key(k.to_string())
}

/// A path one part further down.
pub fn join(p: &[Seg], s: Seg) -> Vec<Seg> {
    let mut v = p.to_vec();
    v.push(s);
    v
}

impl Reader<'_> {
    /// The error at a field given as it is written (`checkpoints[3].line`).
    pub fn at(&self, field: &str, what: String) -> FileError {
        self.err(&path(field), what)
    }

    pub fn err(&self, path: &[Seg], what: String) -> FileError {
        FileError {
            file: self.file.to_string(),
            line: line_of(self.text, path),
            field: field_name(path),
            what,
        }
    }

    /// The field `k` of the object at `path`.
    pub fn get<'v>(&self, v: &'v Value, path: &[Seg], k: &str) -> Result<&'v Value, FileError> {
        let o: &Map<String, Value> = v
            .as_object()
            .ok_or_else(|| self.err(path, "should be an object".into()))?;
        o.get(k)
            .ok_or_else(|| self.err(path, format!("field \"{k}\" is missing")))
    }

    pub fn opt<'v>(&self, v: &'v Value, k: &str) -> Option<&'v Value> {
        v.get(k).filter(|x| !x.is_null())
    }

    pub fn str<'v>(&self, v: &'v Value, path: &[Seg], k: &str) -> Result<&'v str, FileError> {
        let p = join(path, key(k));
        self.get(v, path, k)?
            .as_str()
            .ok_or_else(|| self.err(&p, "should be text".into()))
    }

    pub fn num(&self, v: &Value, path: &[Seg]) -> Result<f64, FileError> {
        v.as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| self.err(path, "should be a number".into()))
    }

    pub fn positive(&self, v: &Value, path: &[Seg]) -> Result<f64, FileError> {
        let x = self.num(v, path)?;
        if x > 0.0 {
            Ok(x)
        } else {
            Err(self.err(path, format!("should be above 0, is {x}")))
        }
    }

    pub fn bool_or(&self, v: &Value, path: &[Seg], k: &str, or: bool) -> Result<bool, FileError> {
        match self.opt(v, k) {
            None => Ok(or),
            Some(b) => b
                .as_bool()
                .ok_or_else(|| self.err(&join(path, key(k)), "should be true or false".into())),
        }
    }

    pub fn arr<'v>(&self, v: &'v Value, path: &[Seg]) -> Result<&'v Vec<Value>, FileError> {
        v.as_array()
            .ok_or_else(|| self.err(path, "should be a list".into()))
    }

    /// The texts of the list at `path`.
    pub fn texts<'v>(&self, v: &'v Value, path: &[Seg]) -> Result<Vec<&'v str>, FileError> {
        self.arr(v, path)?
            .iter()
            .enumerate()
            .map(|(i, x)| {
                x.as_str()
                    .ok_or_else(|| self.err(&join(path, Seg::Idx(i)), "should be text".into()))
            })
            .collect()
    }

    /// The entries of the object at `path`, in the file's order (which the JSON as it is
    /// parsed does not keep). A name it has twice is refused, on the second one's line.
    pub fn entries<'v>(
        &self,
        v: &'v Value,
        path: &[Seg],
    ) -> Result<Vec<(&'v str, &'v Value)>, FileError> {
        let o = v
            .as_object()
            .ok_or_else(|| self.err(path, "should be an object".into()))?;
        self.names_once(path)?;
        let mut all: Vec<(&str, &Value)> = o.iter().map(|(k, x)| (k.as_str(), x)).collect();
        all.sort_by_cached_key(|e| place_of(self.text, &join(path, key(e.0))));
        Ok(all)
    }

    /// Refuses the object at `path` when it has a name twice, on the second one's line.
    fn names_once(&self, path: &[Seg]) -> Result<(), FileError> {
        let Some((name, at)) = named_twice(self.text, place_of(self.text, path)) else {
            return Ok(());
        };
        Err(FileError {
            file: self.file.to_string(),
            line: line_at(self.text, at),
            field: field_name(&join(path, key(&name))),
            what: format!("\"{name}\" is here a second time"),
        })
    }

    /// Refuses the file when an object anywhere in `v`, its value at `path`, has a name twice.
    pub fn every_name_once(&self, v: &Value, path: &[Seg]) -> Result<(), FileError> {
        match v {
            Value::Object(o) => {
                self.names_once(path)?;
                o.iter()
                    .try_for_each(|(k, x)| self.every_name_once(x, &join(path, key(k))))
            }
            Value::Array(a) => a
                .iter()
                .enumerate()
                .try_for_each(|(i, x)| self.every_name_once(x, &join(path, Seg::Idx(i)))),
            _ => Ok(()),
        }
    }

    pub fn list<T>(
        &self,
        v: &Value,
        k: &str,
        each: impl Fn(&Value, &[Seg]) -> Result<T, FileError>,
    ) -> Result<Vec<T>, FileError> {
        let Some(a) = self.opt(v, k) else {
            return Ok(Vec::new());
        };
        let p = vec![key(k)];
        self.arr(a, &p)?
            .iter()
            .enumerate()
            .map(|(i, x)| each(x, &join(&p, Seg::Idx(i))))
            .collect()
    }
}

/// The field's path as written: `checkpoints[2].line`.
pub fn field_name(path: &[Seg]) -> String {
    let mut s = String::new();
    for p in path {
        match p {
            Seg::Key(k) if s.is_empty() => s += k,
            Seg::Key(k) => {
                s.push('.');
                s += k;
            }
            Seg::Idx(i) => s += &format!("[{i}]"),
        }
    }
    s
}

/// The line [1-based] where the value at `path` starts in the text (as far down the path
/// as it goes: a missing field's object).
pub fn line_of(text: &str, path: &[Seg]) -> usize {
    line_at(text, place_of(text, path))
}

/// The line [1-based] of byte `at`.
fn line_at(text: &str, at: usize) -> usize {
    let before = &text.as_bytes()[..at];
    1 + before.iter().filter(|&&c| c == b'\n').count()
}

/// The byte of the text where the value at `path` starts, as `line_of` finds it.
fn place_of(text: &str, path: &[Seg]) -> usize {
    let b = text.as_bytes();
    let mut i = 0;
    for seg in path {
        skip_ws(b, &mut i);
        match (seg, b.get(i)) {
            (Seg::Key(k), Some(b'{')) => {
                i += 1;
                let mut found = false;
                while let Some(name) = next_name(b, &mut i) {
                    if &name == k {
                        found = true;
                        break;
                    }
                    skip_item(b, &mut i);
                }
                if !found {
                    break;
                }
            }
            (Seg::Idx(n), Some(b'[')) => {
                i += 1;
                for _ in 0..*n {
                    skip_ws(b, &mut i);
                    skip_item(b, &mut i);
                }
                skip_ws(b, &mut i);
            }
            _ => break,
        }
    }
    i.min(b.len())
}

/// The first name the object at byte `at` has twice, and where the second one's value starts.
fn named_twice(text: &str, at: usize) -> Option<(String, usize)> {
    let b = text.as_bytes();
    // (Past its `{`.)
    let mut i = at + 1;
    let mut seen = Vec::new();
    while let Some(name) = next_name(b, &mut i) {
        if seen.contains(&name) {
            return Some((name, i.min(b.len())));
        }
        seen.push(name);
        skip_item(b, &mut i);
    }
    None
}

/// The next name of the object `i` is in, and `i` where its value starts; none at its end.
fn next_name(b: &[u8], i: &mut usize) -> Option<String> {
    skip_ws(b, i);
    if b.get(*i) != Some(&b'"') {
        return None;
    }
    let start = *i;
    skip_value(b, i);
    let name = serde_json::from_slice::<String>(&b[start..*i]).unwrap_or_default();
    skip_ws(b, i);
    *i += 1; // ':'
    skip_ws(b, i);
    Some(name)
}

/// Past one value and the comma after it, to the next item of its object or list.
fn skip_item(b: &[u8], i: &mut usize) {
    skip_value(b, i);
    skip_ws(b, i);
    if b.get(*i) == Some(&b',') {
        *i += 1;
    }
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while b.get(*i).is_some_and(|c| c.is_ascii_whitespace()) {
        *i += 1;
    }
}

/// Past one value (a string, a number, a word, an object or a list).
fn skip_value(b: &[u8], i: &mut usize) {
    let mut depth = 0usize;
    let mut in_str = false;
    while let Some(&c) = b.get(*i) {
        *i += 1;
        if in_str {
            match c {
                b'\\' => *i += 1,
                b'"' => {
                    in_str = false;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
            b',' | b':' if depth == 0 => {
                *i -= 1;
                return;
            }
            c if depth == 0 && c.is_ascii_whitespace() => return,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An object's entries come in the file's order, a list's texts in its own; what is
    /// neither is named by its field and line.
    #[test]
    fn entries_and_texts_are_read_in_order_or_named() {
        let text = r#"{
  "keys": {
    "z": ["one", "two"],
    "a": [],
    "m": ["three",
      4]
  }
}"#;
        let r = Reader {
            file: "f.json",
            text,
        };
        let root = parse("f.json", text).unwrap();
        let keys = r.get(&root, &[], "keys").unwrap();
        let all = r.entries(keys, &path("keys")).unwrap();
        let names: Vec<&str> = all.iter().map(|e| e.0).collect();
        assert_eq!(names, ["z", "a", "m"]);
        assert_eq!(r.texts(all[0].1, &path("keys.z")), Ok(vec!["one", "two"]));
        assert_eq!(r.texts(all[1].1, &path("keys.a")), Ok(Vec::new()));
        let e = r.texts(all[2].1, &path("keys.m")).unwrap_err();
        assert_eq!((e.field.as_str(), e.line), ("keys.m[1]", 6));
        let e = r.entries(all[1].1, &path("keys.a")).unwrap_err();
        assert_eq!((e.field.as_str(), e.line), ("keys.a", 4));
    }

    /// A name an object has twice is refused where it comes the second time: the JSON as it is
    /// parsed has the last one alone. The same name in another object is another.
    #[test]
    fn a_name_there_twice_is_refused_at_the_second() {
        let text = r#"{
  "keys": {
    "a": { "b": 1, "c": [{ "a": 2 }] },
    "b": "a",
    "a": 3
  }
}"#;
        let r = Reader {
            file: "f.json",
            text,
        };
        let root = parse("f.json", text).unwrap();
        let keys = r.get(&root, &[], "keys").unwrap();
        let e = r.entries(keys, &path("keys")).unwrap_err();
        assert_eq!((e.field.as_str(), e.line), ("keys.a", 5));
        assert!(e.what.contains("\"a\" is here a second time"), "{e}");
        assert_eq!(r.entries(&root, &[]).unwrap().len(), 1);
        assert_eq!(r.every_name_once(&root, &[]), Err(e));
    }
}
