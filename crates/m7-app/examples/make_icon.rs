//! Renders the 7m app icon procedurally (no external art): a flat, low-poly green
//! open-wheel roadster in side view, sliding past a parking-bay line with a puff of tyre
//! smoke, and a yellow "7m" mark, on a rounded asphalt square.
//!
//! `cargo run -p m7-app --release --example make_icon -- <out.png> [size]` (default 1024).
//! Coordinates below are in a 1024 x 1024 design space and scaled to `size`.

use std::io::BufWriter;

#[derive(Clone, Copy)]
struct Rgba(f32, f32, f32, f32);

fn hex(c: u32, a: f32) -> Rgba {
    let f = |s: u32| ((c >> s) & 0xff) as f32 / 255.0;
    Rgba(f(16), f(8), f(0), a)
}

enum Shape {
    Poly(Vec<(f32, f32)>),
    Circle(f32, f32, f32),
    /// Thick segment (capsule): a, b, half width.
    Seg((f32, f32), (f32, f32), f32),
    /// Arc stroke: centre, radius, half width, from / to angle [deg] (y down, 0 = +x).
    Arc((f32, f32), f32, f32, f32, f32),
    RoundRect(f32, f32, f32, f32, f32),
}

impl Shape {
    fn contains(&self, x: f32, y: f32) -> bool {
        match self {
            Shape::Poly(p) => {
                let mut inside = false;
                let n = p.len();
                for i in 0..n {
                    let (xi, yi) = p[i];
                    let (xj, yj) = p[(i + n - 1) % n];
                    if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                }
                inside
            }
            Shape::Circle(cx, cy, r) => (x - cx).powi(2) + (y - cy).powi(2) <= r * r,
            Shape::Seg(a, b, w) => seg_dist(x, y, *a, *b) <= *w,
            Shape::Arc((cx, cy), r, w, a0, a1) => {
                let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                if (d - r).abs() > *w {
                    return false;
                }
                let mut a = (y - cy).atan2(x - cx).to_degrees();
                while a < *a0 {
                    a += 360.0;
                }
                a <= *a1
            }
            Shape::RoundRect(x0, y0, x1, y1, r) => {
                if x < *x0 || x > *x1 || y < *y0 || y > *y1 {
                    return false;
                }
                let cx = x.clamp(x0 + r, x1 - r);
                let cy = y.clamp(y0 + r, y1 - r);
                (x - cx).powi(2) + (y - cy).powi(2) <= r * r
            }
        }
    }
}

fn seg_dist(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((x - a.0 - t * dx).powi(2) + (y - a.1 - t * dy).powi(2)).sqrt()
}

fn scene() -> (Shape, Vec<(Shape, Rgba)>) {
    use Shape::*;
    // Apple-style icon grid: 824 px tile, 100 px margin, ~185 px corner radius.
    let tile = RoundRect(100.0, 100.0, 924.0, 924.0, 185.0);
    let green = hex(0x2f9e5a, 1.0);
    let green_dark = hex(0x1f7543, 1.0);
    let green_light = hex(0x5cc887, 1.0);
    let tyre = hex(0x15171b, 1.0);
    let hub = hex(0x9aa3ad, 1.0);
    let mut s: Vec<(Shape, Rgba)> = vec![
        // Sky-ish upper asphalt and the ground band.
        (
            Poly(vec![
                (0.0, 0.0),
                (1024.0, 0.0),
                (1024.0, 1024.0),
                (0.0, 1024.0),
            ]),
            hex(0x323843, 1.0),
        ),
        (
            Poly(vec![
                (0.0, 560.0),
                (1024.0, 520.0),
                (1024.0, 1024.0),
                (0.0, 1024.0),
            ]),
            hex(0x262a31, 1.0),
        ),
        // Parking-bay line, slanted.
        (
            Poly(vec![
                (600.0, 1024.0),
                (650.0, 1024.0),
                (735.0, 640.0),
                (700.0, 640.0),
            ]),
            hex(0xe9e4d4, 0.85),
        ),
        // Skid marks.
        (
            Seg((140.0, 742.0), (330.0, 700.0), 13.0),
            hex(0x0d0f12, 0.85),
        ),
        (
            Seg((120.0, 790.0), (300.0, 752.0), 10.0),
            hex(0x0d0f12, 0.7),
        ),
        // Rear wheel (behind the clamshell wing).
        (Circle(330.0, 650.0, 92.0), tyre),
        (Circle(330.0, 650.0, 44.0), hub),
        (Circle(330.0, 650.0, 16.0), tyre),
        // Body: lower facet (dark), upper facet (mid), top highlight.
        (
            Poly(vec![
                (215.0, 640.0),
                (205.0, 565.0),
                (220.0, 515.0),
                (415.0, 515.0),
                (430.0, 545.0),
                (585.0, 545.0),
                (600.0, 535.0),
                (855.0, 565.0),
                (888.0, 600.0),
                (875.0, 640.0),
            ]),
            green,
        ),
        (
            Poly(vec![
                (215.0, 640.0),
                (210.0, 600.0),
                (884.0, 610.0),
                (875.0, 640.0),
            ]),
            green_dark,
        ),
        (
            Poly(vec![
                (600.0, 535.0),
                (855.0, 565.0),
                (850.0, 575.0),
                (600.0, 548.0),
            ]),
            green_light,
        ),
        (
            Poly(vec![
                (220.0, 515.0),
                (415.0, 515.0),
                (420.0, 527.0),
                (217.0, 527.0),
            ]),
            green_light,
        ),
        // Rear clamshell wing over the rear wheel.
        (
            Poly(vec![
                (225.0, 600.0),
                (255.0, 540.0),
                (405.0, 540.0),
                (440.0, 600.0),
                (425.0, 612.0),
                (240.0, 612.0),
            ]),
            green_dark,
        ),
        (
            Poly(vec![
                (255.0, 540.0),
                (405.0, 540.0),
                (415.0, 556.0),
                (248.0, 556.0),
            ]),
            green,
        ),
        // Tyre smoke.
        (Circle(190.0, 665.0, 66.0), hex(0xd9dde3, 0.55)),
        (Circle(150.0, 605.0, 52.0), hex(0xd9dde3, 0.45)),
        (Circle(250.0, 700.0, 44.0), hex(0xd9dde3, 0.5)),
        // Side exhaust.
        (
            Seg((440.0, 628.0), (610.0, 622.0), 10.0),
            hex(0xb8c0c8, 1.0),
        ),
        // Roll bar.
        (Seg((420.0, 545.0), (440.0, 440.0), 9.0), hex(0x2a2d33, 1.0)),
        (Seg((440.0, 440.0), (470.0, 440.0), 9.0), hex(0x2a2d33, 1.0)),
        // Driver's helmet with visor.
        (Circle(505.0, 478.0, 42.0), hex(0xf4f1ea, 1.0)),
        (
            Poly(vec![
                (512.0, 466.0),
                (548.0, 466.0),
                (546.0, 492.0),
                (512.0, 492.0),
            ]),
            hex(0x1b2a3a, 1.0),
        ),
        // Windscreen.
        (
            Poly(vec![
                (596.0, 538.0),
                (622.0, 470.0),
                (634.0, 472.0),
                (612.0, 538.0),
            ]),
            hex(0xbfe3f2, 0.9),
        ),
        // Headlight on its stalk.
        (Seg((805.0, 560.0), (805.0, 530.0), 7.0), hex(0x8a939c, 1.0)),
        (Circle(805.0, 522.0, 24.0), hex(0xd8dee4, 1.0)),
        (Circle(810.0, 522.0, 13.0), hex(0xfff6c8, 1.0)),
        // Front wheel with its cycle wing.
        (Circle(735.0, 650.0, 90.0), tyre),
        (Circle(735.0, 650.0, 43.0), hub),
        (Circle(735.0, 650.0, 16.0), tyre),
        (Arc((735.0, 650.0), 104.0, 13.0, 195.0, 325.0), green),
        (Arc((735.0, 650.0), 108.0, 5.0, 205.0, 300.0), green_light),
    ];
    // The "7m" mark, top left: strokes only.
    let y = hex(0xffd23f, 1.0);
    let w = 26.0;
    s.push((Seg((205.0, 225.0), (320.0, 225.0), w), y));
    s.push((Seg((320.0, 225.0), (250.0, 385.0), w), y));
    s.push((Seg((370.0, 300.0), (370.0, 385.0), w), y));
    s.push((Arc((415.0, 315.0), 45.0, w, 180.0, 360.0), y));
    s.push((Seg((460.0, 315.0), (460.0, 385.0), w), y));
    s.push((Arc((505.0, 315.0), 45.0, w, 180.0, 360.0), y));
    s.push((Seg((550.0, 315.0), (550.0, 385.0), w), y));
    (tile, s)
}

fn render(size: u32) -> Vec<u8> {
    let (tile, shapes) = scene();
    let k = 1024.0 / size as f32;
    const SS: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) * k;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) * k;
                    if !tile.contains(x, y) {
                        continue;
                    }
                    // Premultiplied "over" compositing, back to front.
                    let mut c = [0.0f32; 4];
                    for (shape, Rgba(r, g, b, a)) in &shapes {
                        if shape.contains(x, y) {
                            c = [
                                r * a + c[0] * (1.0 - a),
                                g * a + c[1] * (1.0 - a),
                                b * a + c[2] * (1.0 - a),
                                a + c[3] * (1.0 - a),
                            ];
                        }
                    }
                    for i in 0..4 {
                        acc[i] += c[i];
                    }
                }
            }
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            let un = |v: f32| {
                if a > 0.0 {
                    (v / n / a).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };
            out.extend_from_slice(&[
                (un(acc[0]) * 255.0).round() as u8,
                (un(acc[1]) * 255.0).round() as u8,
                (un(acc[2]) * 255.0).round() as u8,
                (a * 255.0).round() as u8,
            ]);
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: make_icon <out.png> [size]");
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let data = render(size);
    let f = std::fs::File::create(path).expect("cannot create output file");
    let mut enc = png::Encoder::new(BufWriter::new(f), size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::High);
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    println!("{path}: {size} x {size}");
}
