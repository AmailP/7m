//! Classic fixed-step 4th-order Runge–Kutta on flat state arrays (no allocation).

/// Advance `x` by one RK4 step of size `dt`. `f(x, dxdt)` writes the derivative.
pub fn rk4_step<const N: usize, F: FnMut(&[f64; N], &mut [f64; N])>(x: &mut [f64; N], dt: f64, mut f: F) {
    let mut k1 = [0.0; N];
    let mut k2 = [0.0; N];
    let mut k3 = [0.0; N];
    let mut k4 = [0.0; N];
    let mut tmp = [0.0; N];
    f(x, &mut k1);
    for i in 0..N {
        tmp[i] = x[i] + 0.5 * dt * k1[i];
    }
    f(&tmp, &mut k2);
    for i in 0..N {
        tmp[i] = x[i] + 0.5 * dt * k2[i];
    }
    f(&tmp, &mut k3);
    for i in 0..N {
        tmp[i] = x[i] + dt * k3[i];
    }
    f(&tmp, &mut k4);
    for i in 0..N {
        x[i] += dt / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oscillator_error(dt: f64) -> f64 {
        let w = 2.0 * std::f64::consts::PI * 1.5;
        let mut x = [1.0, 0.0];
        let t_end = 2.0;
        let n = (t_end / dt).round() as usize;
        for _ in 0..n {
            rk4_step(&mut x, dt, |s, d| {
                d[0] = s[1];
                d[1] = -w * w * s[0];
            });
        }
        let t = n as f64 * dt;
        ((x[0] - (w * t).cos()).powi(2) + (x[1] / w + (w * t).sin()).powi(2)).sqrt()
    }

    #[test]
    fn rk4_is_fourth_order_on_harmonic_oscillator() {
        let dts = [0.02, 0.01, 0.005, 0.0025];
        let errs: Vec<f64> = dts.iter().map(|&dt| oscillator_error(dt)).collect();
        for i in 0..errs.len() - 1 {
            let order = (errs[i] / errs[i + 1]).log2();
            assert!((order - 4.0).abs() < 0.15, "observed order {order} (errors {errs:?})");
        }
    }
}
