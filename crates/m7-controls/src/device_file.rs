//! What every device file has in common (`assets/controls/`, `assets/wheels/`, a player's
//! own): its header, and its `settings`, read figure by figure as the kind's table says
//! (`figures`); a file's bindings are read by `bindings`. A mistake is named with its line.
//! Fields nobody asks for are let through.

use m7_files::data_file::{self, path, FileError, Reader, Seg};
use serde_json::Value;

/// The form of the files this code reads (their `format`): the second has its figures under
/// other names than the first, its speeds in km/h.
const FORMAT: f64 = 2.0;

/// A device's file, or the players', its header checked.
pub struct DeviceFile<'a> {
    reader: Reader<'a>,
    root: Value,
}

impl<'a> DeviceFile<'a> {
    /// The file whose `kind` is `kind`, `file` its name for the errors. No object in it has a
    /// name twice.
    pub fn open(file: &'a str, text: &'a str, kind: &str) -> Result<DeviceFile<'a>, FileError> {
        let d = DeviceFile {
            reader: Reader { file, text },
            root: data_file::parse(file, text)?,
        };
        let r = &d.reader;
        // (The JSON as it is parsed has the last of two alone: the other would be lost unsaid.)
        r.every_name_once(&d.root, &[])?;
        let (format, now) = (r.num(d.value("format")?, &path("format"))?, FORMAT);
        if format != now {
            let older = (format < now)
                .then_some(", an older game's form: names and units differ, start from the game's")
                .unwrap_or_default();
            return Err(r.at("format", format!("should be {now}, is {format}{older}")));
        }
        r.positive(d.value("revision")?, &path("revision"))?;
        let is = r.str(&d.root, &[], "kind")?;
        if is != kind {
            return Err(r.at("kind", format!("should be \"{kind}\", is \"{is}\"")));
        }
        r.str(&d.root, &[], "name")?;
        Ok(d)
    }

    /// The value at `field`, its path as it is written (`settings.brake.press_speed`).
    fn value(&self, field: &str) -> Result<&Value, FileError> {
        let whole = path(field);
        let mut v = &self.root;
        for (i, seg) in whole.iter().enumerate() {
            if let Seg::Key(k) = seg {
                v = self.reader.get(v, &whole[..i], k)?;
            }
        }
        Ok(v)
    }

    /// The number at `settings.<place>` (`brake.press_speed`), any.
    pub fn number(&self, place: &str) -> Result<f64, FileError> {
        let field = format!("settings.{place}");
        self.reader.num(self.value(&field)?, &path(&field))
    }

    /// The whole file and its reader, for a section that is not figures (`bindings`).
    pub fn json(&self) -> (Reader<'a>, &Value) {
        (self.reader, &self.root)
    }

    /// The refusal of the figure at `settings.<place>`.
    pub fn refused(&self, place: &str, what: String) -> FileError {
        self.reader.at(&format!("settings.{place}"), what)
    }
}

/// `text`, a device's file, with one edit: for the kinds' own tests.
#[cfg(any(test, feature = "test-helpers"))]
pub fn edited(text: &str, edit: impl Fn(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(text).unwrap();
    edit(&mut v);
    serde_json::to_string_pretty(&v).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FILE: &str = r#"{
  "format": 2,
  "revision": 1,
  "kind": "wheel",
  "name": "Mine",
  "settings": { "a": { "b": 2, "c": "3" } }
}"#;

    #[test]
    fn a_figure_is_read_or_named() {
        let d = DeviceFile::open("f.json", FILE, "wheel").unwrap();
        assert_eq!(d.number("a.b"), Ok(2.0));
        let e = d.number("a.c").unwrap_err();
        assert_eq!((e.field.as_str(), e.line), ("settings.a.c", 6));
        let e = d.number("a.d").unwrap_err();
        assert_eq!(e.field, "settings.a");
        assert!(e.what.contains("\"d\" is missing"), "{e}");
        let e = d.refused("a.b", "why".into());
        assert_eq!((e.field.as_str(), e.what.as_str()), ("settings.a.b", "why"));
    }

    #[test]
    fn a_wrong_header_is_refused_with_its_field() {
        let field = |edit: fn(&mut Value)| {
            let text = edited(FILE, edit);
            let refused = DeviceFile::open("f.json", &text, "wheel").err();
            refused.expect("refused").field
        };
        assert_eq!(field(|v| v["kind"] = json!("keyboard")), "kind");
        assert_eq!(field(|v| v["format"] = json!(1)), "format");
        assert_eq!(field(|v| v["revision"] = json!(0)), "revision");
        assert_eq!(field(|v| v["name"] = json!(3)), "name");
    }

    /// A name an object has twice is refused at the second, a section's or a figure's.
    #[test]
    fn a_name_there_twice_is_refused_at_the_second() {
        for (once, twice, field) in [
            (
                "\"settings\": {",
                "\"settings\": {},\n  \"settings\": {",
                "settings",
            ),
            ("\"b\": 2,", "\"b\": 2,\n  \"b\": 4,", "settings.a.b"),
        ] {
            let text = FILE.replace(once, twice);
            assert_ne!(text, FILE);
            let e = DeviceFile::open("f.json", &text, "wheel").err();
            let e = e.expect(field);
            assert_eq!((e.field.as_str(), e.line), (field, 7), "{e}");
            assert!(e.what.contains("second time"), "{e}");
        }
    }
}
