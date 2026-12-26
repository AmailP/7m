//! What a file is, by its content: its name is never asked.

/// What a file's content is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// An extract of the map: Overpass JSON whose header names OpenStreetMap.
    MapExtract,
    /// Heights as a GeoTIFF: one 32-bit floating-point sample to a pixel.
    HeightTiff,
    /// Heights as an ESRI ASCII grid.
    HeightGrid,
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
        } else if b.get(..5).is_some_and(|w| w.eq_ignore_ascii_case(b"ncols")) && b.get(5).is_some_and(|c| c.is_ascii_whitespace()) {
            Form::HeightGrid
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
            Form::HeightGrid => "an ASCII grid of heights",
            Form::Picture => "a picture",
            Form::Compiled => "a file compiled by this project",
            Form::Other => "a file of no known form",
        }
    }
}

/// Whether a TIFF holds one 32-bit float to a pixel; None where it is no whole TIFF.
fn tiff(b: &[u8]) -> Option<bool> {
    let le = b.starts_with(b"II");
    let u16_at = |at: usize| b.get(at..at + 2).map(|s| if le { u16::from_le_bytes([s[0], s[1]]) } else { u16::from_be_bytes([s[0], s[1]]) });
    let u32_at = |at: usize| Some(if le { u16_at(at)? as u32 | (u16_at(at + 2)? as u32) << 16 } else { (u16_at(at)? as u32) << 16 | u16_at(at + 2)? as u32 });
    if u16_at(2)? != 42 {
        return None;
    }
    let dir = u32_at(4)? as usize;
    // (what a TIFF without the tag has: 1 sample, of 1 bit, a whole number)
    let (mut samples, mut bits, mut format) = (1, 1, 1);
    for k in 0..u16_at(dir)? as usize {
        let at = dir + 2 + 12 * k;
        let one = u16_at(at + 2)? == 3 && u32_at(at + 4)? == 1;
        // (more than one value is one for each of several samples)
        let v = if one { u16_at(at + 8)? } else { 0 };
        match u16_at(at)? {
            277 => samples = v,
            258 => bits = v,
            339 => format = v,
            _ => {}
        }
    }
    Some((samples, bits, format) == (1, 32, 3))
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
