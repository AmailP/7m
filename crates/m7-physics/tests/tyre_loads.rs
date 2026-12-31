//! What a tyre's coefficients are for, `fz0`, goes with what the tyre may carry: 3000 N for the 530 kg of load index 86, la Zeppa's
//! 195/60 R14. Two tyres of one build bend their curves at the same share of what they may carry (similarity; a rating is for the
//! tyre's rated pressure, the cars run at others, and that is not corrected for). The 3000 N is an estimate: with it the cornering
//! stiffness is highest near 5100 N, about the 530 kg. The small cars on il Camoscio's tyre go by his 2400 N and the tyre's size
//! instead (their files), and la Zeppa's own 195/55 R15 has kept the 3000 N of her other set, where the rule gives 2915.
//!
//! The carcass goes with it: the tread's force builds up over 0.22 m of rolling lengthways and 0.55 m sideways, and
//! the damping is la Zeppa's 1100 and 550 N s/m by the load.

use m7_physics::CarFile;

/// Car, tyre set, load a front and a rear tyre may carry [kg]: the load index sellers list for the size, of a make of the time where one
/// was found, in the standard table's kilograms.
const CARRIES: [(&str, &str, f64, f64); 8] = [
    ("visiera", "70", 580.0, 580.0),
    ("visiera", "50", 530.0, 615.0),
    ("cassapanca", "185", 600.0, 600.0),
    ("cassapanca", "70", 560.0, 560.0),
    ("zeppa", "60", 530.0, 530.0),
    ("grintosa", "50", 530.0, 530.0),
    ("grintosa", "45", 487.0, 487.0),
    ("grintosa", "55", 515.0, 515.0),
];

#[test]
fn a_tyres_reference_load_goes_with_what_it_may_carry() {
    for (car, tyres, front, rear) in CARRIES {
        let file = CarFile::of_the_repository(car);
        let set = file.tyre_set(tyres).unwrap_or_else(|| panic!("{car} has no tyres {tyres}"));
        for (t, kg) in [(&set.front, front), (&set.rear, rear)] {
            let want = 3000.0 * kg / 530.0;
            assert!((t.fz0 - want).abs() < 0.5, "{car} {tyres}: {} N, {kg} kg gives {want:.1}", t.fz0);
            let across = t.ky1 * t.fz0 * (2.0 * (1.0 / t.ky2).atan()).sin();
            for (what, is, rule) in [
                ("rolling lengthways", t.kx * t.fz0 / t.carcass_kx, 0.22),
                ("rolling sideways", across / t.carcass_ky, 0.55),
                ("damping lengthways", t.carcass_dx, 1100.0 * t.fz0 / 3000.0),
                ("damping sideways", t.carcass_dy, 550.0 * t.fz0 / 3000.0),
            ] {
                assert!((is / rule - 1.0).abs() < 2e-3, "{car} {tyres}: {what} {is}, the rule gives {rule}");
            }
        }
    }
}
