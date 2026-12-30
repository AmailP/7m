//! What a file is, by its content: its name is never asked.

/// How the first line of a file of outlines begins; the UTM zone of its coordinates follows.
pub const OUTLINES: &str = "# outlines, UTM zone ";

/// What a file's content is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// An extract of the map: Overpass JSON whose header names OpenStreetMap.
    MapExtract,
    /// Heights as a TIFF: whole numbers of 16 bits or more, or floating-point numbers, that are
    /// no colours.
    HeightTiff,
    /// Outlines as text, whose first line says so ([`OUTLINES`]).
    Outlines,
    /// A part of a map as a shapefile: its shapes (`.shp`) or the table of what they are (`.dbf`).
    Shapes,
    /// A picture: JPEG, PNG, or a TIFF that is no grid of heights.
    Picture,
    /// A file this project compiled (a brick, a list, a scene file, a model: they all begin
    /// with `M7`), or a zip, as a pack of them is.
    Compiled,
    /// None of these.
    Other,
}

impl Form {
    pub fn of(b: &[u8]) -> Form {
        if b.starts_with(b"M7") || b.starts_with(b"PK\x03\x04") {
            Form::Compiled
        } else if b.starts_with(b"\xff\xd8\xff") || b.starts_with(b"\x89PNG") {
            Form::Picture
        } else if b.starts_with(b"II") || b.starts_with(b"MM") {
            match tiff(b) {
                Some(true) => Form::HeightTiff,
                Some(false) => Form::Picture,
                None => Form::Other,
            }
        } else if b.starts_with(OUTLINES.as_bytes()) {
            Form::Outlines
        } else if shapes(b) || table(b) {
            Form::Shapes
        } else if map_extract(b) {
            Form::MapExtract
        } else {
            Form::Other
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Form::MapExtract => "an extract of the map",
            Form::HeightTiff => "a GeoTIFF of heights",
            Form::Outlines => "a list of outlines",
            Form::Shapes => "a part of a shapefile",
            Form::Picture => "a picture",
            Form::Compiled => "a file compiled by this project",
            Form::Other => "a file of no known form",
        }
    }
}

/// Whether a TIFF or a BigTIFF holds numbers that can be heights and are no colours; None where
/// it is no whole TIFF.
fn tiff(b: &[u8]) -> Option<bool> {
    let le = b.starts_with(b"II");
    // (a whole number of `n` bytes)
    let at = |at: usize, n: usize| {
        let s = b.get(at..at.checked_add(n)?)?;
        let add = |v: u64, c: &u8| v << 8 | *c as u64;
        Some(if le { s.iter().rev().fold(0, add) } else { s.iter().fold(0, add) })
    };
    // Of either kind: where the directory begins, the bytes of its count, of an entry, and of a
    // count or a value in one.
    let (dir, head, step, wide) = match at(2, 2)? {
        42 => (at(4, 4)?, 2, 12, 4),
        43 if at(4, 2)? == 8 => (at(8, 8)?, 8, 20, 8),
        _ => return None,
    };
    let dir = usize::try_from(dir).ok()?;
    // (what a TIFF without the tag has: samples of 1 bit, whole numbers)
    let (mut bits, mut format, mut meaning) = (1, 1, None);
    for k in 0..usize::try_from(at(dir, head)?).ok()? {
        let e = dir.checked_add(head + step * k)?;
        let (tag, kind, count) = (at(e, 2)?, at(e + 2, 2)?, at(e + 4, wide)?);
        // (one value for each sample: the first says it, and the reader stops where they differ)
        let value = if kind != 3 {
            None
        } else if count.checked_mul(2)? <= wide as u64 {
            at(e + 4 + wide, 2)
        } else {
            at(usize::try_from(at(e + 4 + wide, wide)?).ok()?, 2)
        };
        match tag {
            258 => bits = value?,
            262 => meaning = value,
            339 => format = value?,
            _ => {}
        }
    }
    // (262: 0 and 1 are shades, darkest or lightest first, and what a grid of numbers has; the
    // others are colours)
    Some(bits >= 16 && matches!(format, 1..=3) && matches!(meaning, Some(0 | 1)))
}

/// Whether this is a shapefile's main file: its number, and its length as it says itself.
fn shapes(b: &[u8]) -> bool {
    let at = |n: usize| b.get(n..n + 4).map(|v| u32::from_be_bytes(v.try_into().unwrap()) as usize);
    at(0) == Some(9994) && at(24).and_then(|n| n.checked_mul(2)) == Some(b.len())
}

/// Whether this is a dBASE table: its version, and a length that is its header's and its rows'
/// (and an end's mark, or none).
fn table(b: &[u8]) -> bool {
    let Some(h) = b.get(..32).filter(|h| h[0] == 3) else { return false };
    let short = |n: usize| u16::from_le_bytes([h[n], h[n + 1]]) as usize;
    let (rows, head, row) = (u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize, short(8), short(10));
    let long = rows.checked_mul(row).and_then(|n| n.checked_add(head));
    head > 64 && row > 1 && long.is_some_and(|n| b.len() == n || b.len() == n + 1)
}

/// Whether this is JSON whose header, before its elements, is an answer of the map's
/// service about OpenStreetMap's data.
fn map_extract(b: &[u8]) -> bool {
    let head = &b[..b.len().min(4096)];
    let find = |w: &[u8]| head.windows(w.len()).position(|x| x == w);
    let first = head.iter().find(|c| !c.is_ascii_whitespace());
    let (Some(b'{'), Some(end)) = (first, find(b"\"elements\"")) else { return false };
    let before = |w: &[u8]| find(w).is_some_and(|at| at < end);
    before(b"\"osm3s\"") && before(b"www.openstreetmap.org")
}
