//! The coarse model of the ground, posts on whole arc seconds: the ground past the lidar and in
//! its holes.

use crate::heights::Tile;
use crate::lidar::Files;
use crate::system::System;

/// How far a post may lie off its whole arc second [arc seconds].
const OFF: f64 = 1e-3;

/// A file's posts: the arc seconds of the first (north, east; row by row southwards).
struct Posts {
    north: i64,
    east: i64,
    cols: usize,
    rows: usize,
    h: Vec<f64>,
}

pub struct Coarse {
    tiles: Vec<Posts>,
    /// The source's place among the inputs', if there is one.
    pub source: Option<usize>,
}

impl Coarse {
    /// Those of these files that overlap one of the boxes of latitude and longitude [south, north,
    /// west, east].
    pub fn load(files: &Files, boxes: &[[f64; 4]]) -> Result<Coarse, String> {
        let source = files.entries.first().map(|e| e.source);
        if let Some(e) = files.entries.iter().find(|e| Some(e.source) != source) {
            let name = |n: usize| &files.inputs.sources()[n].name;
            return Err(format!("{}: a second coarse model, '{}' beside '{}'", e.path, name(e.source), name(source.unwrap_or(0))));
        }
        let mut tiles = Vec::new();
        for e in &files.entries {
            let t = Tile::of(files, e)?;
            let seconds = |v: f64| {
                let s = v * 3600.0;
                ((s - s.round()).abs() < OFF).then_some(s.round() as i64)
            };
            // (the last post too: a step that is not quite one adds up)
            let ([x0, y0], [x1, y1]) = (t.at(0.0, 0.0), t.at(t.cols as f64 - 1.0, t.rows as f64 - 1.0));
            let ends = (matches!(t.system, System::Degrees) && t.place[2] == 0.0 && t.place[4] == 0.0).then(|| Some([seconds(y0)?, seconds(x0)?, seconds(y1)?, seconds(x1)?])).flatten();
            let Some([north, east, south, end]) = ends.filter(|e| e[0] - e[2] == t.rows as i64 - 1 && e[3] - e[1] == t.cols as i64 - 1) else {
                return Err(format!("{}: posts that do not lie on whole arc seconds, one on each, from the north-west", t.path));
            };
            let [n, w, s, o] = [north, east, south, end].map(|v| v as f64 / 3600.0);
            if boxes.iter().any(|b| s <= b[1] && n >= b[0] && w <= b[3] && o >= b[2]) {
                tiles.push(Posts { north, east, cols: t.cols, rows: t.rows, h: t.heights(files, e)? });
            }
        }
        Ok(Coarse { tiles, source })
    }

    /// The model's own post `a` arc seconds north and `b` east, None outside the tiles or
    /// where it has no data.
    pub fn post(&self, a: i64, b: i64) -> Option<f64> {
        self.tiles.iter().find_map(|t| {
            let (row, col) = (t.north - a, b - t.east);
            let inside = row >= 0 && col >= 0 && row < t.rows as i64 && col < t.cols as i64;
            inside.then(|| t.h[row as usize * t.cols + col as usize]).filter(|h| !h.is_nan())
        })
    }

    /// Whether a file has posts inside the degree square with this south and west side: more than
    /// the line it shares with the file beside it.
    pub fn has_square(&self, south: i64, west: i64) -> bool {
        let [s, w] = [south, west].map(|v| v * 3600);
        self.tiles.iter().any(|t| t.north > s + 1 && t.north - (t.rows as i64) < s + 3598 && t.east < w + 3599 && t.east + t.cols as i64 > w + 2)
    }
}
