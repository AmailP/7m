//! Places of the scene packs up to pack 5 (UTM grid metres about the scene's origin) in the
//! metres of today's packs and scene bricks (the frame of the scene's level-5 cell,
//! `geo::Tangent::cells`): standard input to standard output, line by line.
//!
//! ```text
//! cargo run --release -p m7-scene --example places -- tusa-cefalu < old.shots > new.shots
//! ```
//!
//! A line is converted where it holds
//! - a car's place `X,Z`, `X,Z,H` or `X,Z,H,free` (`--at`, a `--shots` line's second word):
//!   the point, and the heading turned by the two grids' angle there (half a degree or so);
//! - six numbers after the word `look`: the eye and the target (heights unchanged);
//! - `[X, Z]`, a point in source text, to 0.1 m.
//!
//! With the scene file of an old pack and a new one as well, `s NUMBER` (a station of road
//! 0) becomes the station of the same place on the new road: `-- SCENE OLD.m7scene
//! NEW.m7scene`. Everything else passes unchanged.
use m7_scene::geo::{LocalFrame, Tangent};
use std::io::BufRead;

struct Places {
    from: LocalFrame,
    to: LocalFrame,
}

impl Places {
    /// The scene's window file (tracked in `data/`) gives the old packs' origin.
    fn of(scene: &str) -> Result<Places, String> {
        let file = format!("data/{scene}/window.json");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let w: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        let pair = |k: &str| Some([w[k][0].as_f64()?, w[k][1].as_f64()?]);
        let zone = w["crs"].as_str().and_then(|c| c.strip_prefix("EPSG:258")).and_then(|z| z.parse().ok());
        let (Some(o), Some(ll), Some(zone)) = (pair("origin_utm"), pair("origin_latlon"), zone) else {
            return Err(format!("{file}: no origin"));
        };
        let (old, new) = (LocalFrame::utm(o, zone), LocalFrame::of_tangent(Tangent::cells(ll[0], ll[1]), zone));
        Ok(Places { from: old, to: new })
    }
    fn point(&self, p: [f64; 2]) -> [f64; 2] {
        let [lat, lon] = self.from.local_to_latlon(p);
        self.to.latlon_to_local(lat, lon)
    }
    /// A car's heading [deg, anticlockwise from +x, east], by a step of 10 m that way.
    fn heading(&self, p: [f64; 2], deg: f64) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let (a, b) = (self.point(p), self.point([p[0] + 10.0 * c, p[1] - 10.0 * s]));
        (a[1] - b[1]).atan2(b[0] - a[0]).to_degrees()
    }
    fn word(&self, w: &str, look: bool) -> Option<String> {
        let (body, free) = w.strip_suffix(",free").map_or((w, ""), |b| (b, ",free"));
        let v: Vec<f64> = body.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        match v[..] {
            [x, z, h] if !look => {
                let p = self.point([x, z]);
                Some(format!("{:.2},{:.2},{:.2}{free}", p[0], p[1], self.heading([x, z], h)))
            }
            // (a place without a heading; `0,1` and the like in other words are left alone)
            [x, z] if !look && x.abs().max(z.abs()) >= 100.0 => {
                let p = self.point([x, z]);
                Some(format!("{:.2},{:.2}{free}", p[0], p[1]))
            }
            [ex, ey, ez, tx, ty, tz] if look => {
                let (e, t) = (self.point([ex, ez]), self.point([tx, tz]));
                Some(format!("{:.2},{ey},{:.2},{:.2},{ty},{:.2}", e[0], e[1], t[0], t[1]))
            }
            _ => None,
        }
    }
    /// `[X, Z]` pairs of source text.
    fn pairs(&self, line: &str) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(i) = rest.find('[') {
            let (head, tail) = rest.split_at(i + 1);
            out += head;
            rest = tail;
            let Some(j) = rest.find(']') else { break };
            let v: Vec<Option<f64>> = rest[..j].split(',').map(|n| n.trim().parse().ok()).collect();
            if let [Some(x), Some(z)] = v[..] {
                let p = self.point([x, z]);
                out += &format!("{:.1}, {:.1}", p[0], p[1]);
                rest = &rest[j..];
            }
        }
        out + rest
    }
}

fn load(file: &str) -> Result<m7_scene::SceneTerrain, String> {
    let s = m7_scene::Scene::load(std::path::Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    Ok(m7_scene::SceneTerrain::new(&s))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scene = args.first().ok_or("usage: places SCENE [OLD.m7scene NEW.m7scene] < lines")?;
    let places = Places::of(scene)?;
    let roads = match &args[1..] {
        [old, new] => Some((load(old)?, load(new)?)),
        _ => None,
    };
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let mut before = "";
        let words: Vec<String> = line
            .split(' ')
            .map(|w| {
                let station = roads.as_ref().filter(|_| before == "s").and_then(|(old, new)| {
                    let (p, _, _) = old.road_point(0, w.parse().ok()?, 0.0);
                    let p = places.point(p);
                    new.nearest_on(0, p[0], p[1]).map(|(s, _, _)| format!("{s:.1}"))
                });
                let new = station.or_else(|| places.word(w, before == "look"));
                before = w;
                new.unwrap_or_else(|| w.to_string())
            })
            .collect();
        println!("{}", places.pairs(&words.join(" ")));
    }
    Ok(())
}
