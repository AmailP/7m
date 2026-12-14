//! Debug views for the baker: the orthophoto with lines drawn over it (JPEG).

use super::input::Ortho;
use super::line::P2;

/// Render the local rectangle [x0, x1] × [z0, z1] at `px` metres per pixel, north up, with
/// the given polylines drawn on top, and save it as a JPEG.
pub fn view(path: &std::path::Path, ortho: &Ortho, rect: [f64; 4], px: f64, lines: &[(&[P2], [u8; 3])]) -> Result<(), String> {
    let w = ((rect[1] - rect[0]) / px).round() as u32;
    let h = ((rect[3] - rect[2]) / px).round() as u32;
    let mut buf = vec![0u8; (w * h * 3) as usize];
    for j in 0..h {
        for i in 0..w {
            let x = rect[0] + (i as f64 + 0.5) * px;
            let z = rect[2] + (j as f64 + 0.5) * px;
            let c = ortho.rgb(x, z).unwrap_or([0.0, 0.0, 40.0]);
            let k = ((j * w + i) * 3) as usize;
            for (q, v) in c.iter().enumerate() {
                buf[k + q] = *v as u8;
            }
        }
    }
    for (pl, col) in lines {
        for seg in pl.windows(2) {
            let n = ((seg[1][0] - seg[0][0]).hypot(seg[1][1] - seg[0][1]) / (px * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let x = seg[0][0] + t * (seg[1][0] - seg[0][0]);
                let z = seg[0][1] + t * (seg[1][1] - seg[0][1]);
                let i = ((x - rect[0]) / px) as i64;
                let j = ((z - rect[2]) / px) as i64;
                if i >= 0 && j >= 0 && (i as u32) < w && (j as u32) < h {
                    let at = ((j as u32 * w + i as u32) * 3) as usize;
                    buf[at..at + 3].copy_from_slice(col);
                }
            }
        }
    }
    image::save_buffer_with_format(path, &buf, w, h, image::ExtendedColorType::Rgb8, image::ImageFormat::Jpeg).map_err(|e| e.to_string())
}
