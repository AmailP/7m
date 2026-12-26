//! Lists of records as columns of whole numbers: one function a record says its fields in
//! order, and the same function writes and reads them, so the two cannot differ.
//!
//! Each column holds one field of all records, each value as the step from the one before
//! ([`step`]): what changes little is short, and deflates well. A damaged brick is an error
//! ([`Columns::done`]), whatever its bytes.

use m7_cells::object::{read_step, read_varint, step, take, varint};

/// A field that is a whole number.
pub trait Whole: Copy {
    fn to(self) -> i64;
    /// None: not a value of this type.
    fn of(v: i64) -> Option<Self>;
}

impl Whole for u8 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<u8> {
        u8::try_from(v).ok()
    }
}

impl Whole for i8 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<i8> {
        i8::try_from(v).ok()
    }
}

impl Whole for u16 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<u16> {
        u16::try_from(v).ok()
    }
}

impl Whole for i32 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<i32> {
        i32::try_from(v).ok()
    }
}

impl Whole for u32 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<u32> {
        u32::try_from(v).ok()
    }
}

impl Whole for bool {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<bool> {
        [false, true].get(usize::try_from(v).ok()?).copied()
    }
}

/// (An element's number in the map: all 64 bits, as a signed number.)
impl Whole for u64 {
    fn to(self) -> i64 {
        self as i64
    }
    fn of(v: i64) -> Option<u64> {
        Some(v as u64)
    }
}

#[derive(Default)]
struct Column {
    bytes: Vec<u8>,
    /// How far it is read.
    at: usize,
    /// The last value, and for a line's points the last step.
    last: i64,
    slope: i64,
}

/// The columns of a list, being written or read.
#[derive(Default)]
pub struct Columns {
    columns: Vec<Column>,
    reading: bool,
    wrong: Option<String>,
}

impl Columns {
    pub fn writer() -> Columns {
        Columns::default()
    }

    pub fn reader(b: &[u8]) -> Result<Columns, String> {
        let mut out = Columns { reading: true, ..Default::default() };
        let mut at = 0;
        while at < b.len() {
            let n = read_varint(b, &mut at)?;
            out.columns.push(Column { bytes: take(b, &mut at, n)?.to_vec(), ..Default::default() });
        }
        Ok(out)
    }

    /// The bytes of what was written.
    pub fn bytes(self) -> Vec<u8> {
        let mut out = Vec::new();
        for c in self.columns {
            varint(&mut out, c.bytes.len() as u64);
            out.extend(c.bytes);
        }
        out
    }

    /// Whether what was read is whole: no fault, no byte left.
    pub fn done(self) -> Result<(), String> {
        match self.wrong {
            Some(e) => Err(format!("brick: {e}")),
            None if self.columns.iter().any(|c| c.at != c.bytes.len()) => Err("brick: bytes left after a list".into()),
            None => Ok(()),
        }
    }

    fn fail(&mut self, e: impl Into<String>) {
        self.wrong.get_or_insert(e.into());
    }

    fn column(&mut self, c: usize) -> &mut Column {
        if self.columns.len() <= c {
            self.columns.resize_with(c + 1, Default::default);
        }
        &mut self.columns[c]
    }

    /// The next number of column `c`: written, or read into `v`.
    fn next(&mut self, c: usize, v: i64) -> i64 {
        if self.wrong.is_some() {
            return v;
        }
        let reading = self.reading;
        let col = self.column(c);
        if !reading {
            step(&mut col.bytes, v);
            return v;
        }
        match read_step(&col.bytes, &mut col.at) {
            Ok(v) => v,
            Err(e) => {
                self.fail(e);
                v
            }
        }
    }

    fn keep<T: Whole>(&mut self, v: &mut T, now: i64) {
        if self.reading {
            match T::of(now) {
                Some(x) => *v = x,
                None => self.fail("a value out of its range"),
            }
        }
    }

    /// A number, near the one before it in its column.
    pub fn n<T: Whole>(&mut self, c: usize, v: &mut T) {
        let last = self.column(c).last;
        let now = last.wrapping_add(self.next(c, v.to().wrapping_sub(last)));
        self.column(c).last = now;
        self.keep(v, now);
    }

    /// How many: written, or read. (Never trusted for room: a list grows as it is read.)
    fn count(&mut self, c: usize, n: usize) -> usize {
        let n = self.next(c, n as i64);
        if n < 0 {
            self.fail("a list of less than nothing");
        }
        n.max(0) as usize
    }

    /// A list, its length in column `c`. Each of its records has to have a field.
    pub fn list<T: Default>(&mut self, c: usize, v: &mut Vec<T>, mut each: impl FnMut(&mut Columns, &mut T)) {
        let n = self.count(c, v.len());
        if !self.reading {
            v.iter_mut().for_each(|x| each(self, x));
            return;
        }
        for _ in 0..n {
            let mut x = T::default();
            each(self, &mut x);
            if self.wrong.is_some() {
                return;
            }
            v.push(x);
        }
    }

    /// A list of numbers in column `c + 1`, its length in `c`.
    pub fn numbers<T: Whole + Default>(&mut self, c: usize, v: &mut Vec<T>) {
        self.list(c, v, |o, x| o.n(c + 1, x));
    }

    pub fn text(&mut self, c: usize, v: &mut String) {
        let n = self.count(c, v.len());
        if self.wrong.is_some() {
            return;
        }
        if !self.reading {
            let b = v.clone().into_bytes();
            self.column(c).bytes.extend(b);
            return;
        }
        let col = self.column(c);
        match take(&col.bytes, &mut col.at, n as u64).and_then(|b| std::str::from_utf8(b).map_err(|e| e.to_string())) {
            Ok(s) => *v = s.to_string(),
            Err(e) => self.fail(e),
        }
    }

    /// A line's points in three columns from `c`: how many, then x and z, each as how much its
    /// step differs from the step before (a line that runs on straight is nothing but zeros).
    pub fn points(&mut self, c: usize, v: &mut Vec<[i32; 2]>) {
        let mut first = true;
        self.list(c, v, |o, p| {
            for (k, x) in p.iter_mut().enumerate() {
                let at = c + 1 + k;
                let (last, slope) = (o.column(at).last, if first { 0 } else { o.column(at).slope });
                let ahead = last.wrapping_add(slope);
                let now = ahead.wrapping_add(o.next(at, x.to().wrapping_sub(ahead)));
                let col = o.column(at);
                (col.slope, col.last) = (if first { 0 } else { now.wrapping_sub(last) }, now);
                o.keep(x, now);
            }
            first = false;
        });
    }
}
