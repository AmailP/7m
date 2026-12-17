//! The drawer's Records tab: the driver's name, and the board of the coast road's timed
//! run (`road_records::Records::board`): the best run per car and per driver on the
//! course as it is now, with their splits, then the older course versions' bests under
//! their notes.

use crate::course_run::Runs;
use crate::courses::clock_text;
use crate::drawer::{DIM, YELLOW};
use crate::road_records::{self, Record};
use crate::sim::Sim;
use bevy_egui::egui;

pub fn records_tab(ui: &mut egui::Ui, runs: &mut Runs, sim: &Sim, toasts: &mut Vec<String>) {
    // The driver's name: kept when the field is left (Enter or a click elsewhere).
    let id = egui::Id::new("records_driver_edit");
    let mut text: String = ui
        .data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| runs.driver.clone());
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Driver").color(YELLOW));
        let r = ui.add(
            egui::TextEdit::singleline(&mut text)
                .desired_width(170.0)
                .char_limit(road_records::NAME_MAX),
        );
        if r.lost_focus() {
            let name = road_records::clean_name(&text);
            if name != runs.driver {
                match runs.set_driver(&name) {
                    Ok(()) => toasts.push(format!("driver: {name}")),
                    Err(e) => toasts.push(e),
                }
            }
            text = runs.driver.clone();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, text));
    ui.label(
        egui::RichText::new("Records are kept under this name, by car and set-up.")
            .color(DIM)
            .small(),
    );
    ui.add_space(6.0);

    // The course as it is now, or the last one seen.
    let version = runs
        .coast
        .as_ref()
        .map(|c| c.version.clone())
        .or_else(|| runs.records.courses.last().map(|c| c.version.clone()));
    match &runs.coast {
        Some(c) => {
            ui.label(
                egui::RichText::new(format!("{} to {}", c.start.name, c.finish.name))
                    .color(YELLOW)
                    .strong(),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{:.2} km, {} splits, course version {} (scene {})",
                    c.length() / 1000.0,
                    c.splits.len(),
                    c.version,
                    c.scene
                ))
                .color(DIM)
                .small(),
            );
        }
        None => {
            let on = if sim.road.is_some() {
                "another scene"
            } else {
                "the parking lot"
            };
            let key =
                |k: &Option<String>, none: &str| k.clone().unwrap_or_else(|| none.to_string());
            ui.label(
                egui::RichText::new(format!(
                    "The timed run is on the coast road, from the Lampare at Castel di Tusa to Cefalù: {} for the next scene until the coast road, then {} for the start line. You are on {on}.",
                    key(&runs.next_scene_key, "the next-scene key"),
                    key(&runs.restart_key, "the restart key"),
                ))
                .color(DIM),
            );
        }
    }
    let board = runs.records.board(version.as_deref());
    ui.add_space(4.0);
    section(ui, "By car", &board.by_car, "car");
    section(ui, "By driver", &board.by_driver, "driver");
    if board.by_car.is_empty() {
        ui.label(egui::RichText::new("No runs on this course version yet.").color(DIM));
    }
    if !board.older.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Older course versions (kept, not compared)").color(YELLOW));
        for (i, (note, rows)) in board.older.iter().enumerate() {
            egui::CollapsingHeader::new(egui::RichText::new(note).small())
                .id_salt(("older", i))
                .show(ui, |ui| {
                    for (k, r) in rows {
                        row(ui, k, r, ("old", i));
                    }
                });
        }
    }
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(format!(
            "Kept in {}",
            if cfg!(target_arch = "wasm32") {
                "this browser's storage".to_string()
            } else {
                road_records::Records::file().display().to_string()
            }
        ))
        .color(DIM)
        .small(),
    );
}

fn section(ui: &mut egui::Ui, title: &str, rows: &[(String, Record)], salt: &str) {
    if rows.is_empty() {
        return;
    }
    ui.label(egui::RichText::new(title).color(YELLOW));
    for (k, r) in rows {
        row(ui, k, r, (salt, 0));
    }
    ui.add_space(4.0);
}

fn row(ui: &mut egui::Ui, key: &str, r: &Record, salt: (&str, usize)) {
    let head = format!("{}  {}", clock_text(r.time), key);
    egui::CollapsingHeader::new(egui::RichText::new(head).monospace())
        .id_salt((salt, key, r.driver.as_str(), r.class.fit.as_str()))
        .show(ui, |ui| {
            let mut who = format!("{}, {}", r.driver, r.class.car_label);
            let notes = r.class.notes();
            if !notes.is_empty() {
                who += &format!(" ({notes})");
            }
            ui.label(egui::RichText::new(who).small());
            for s in &r.splits {
                ui.label(
                    egui::RichText::new(format!(
                        "{:5.2} km  {}  {}",
                        s.m / 1000.0,
                        clock_text(s.t),
                        s.name
                    ))
                    .monospace()
                    .small(),
                );
            }
            ui.label(
                egui::RichText::new(format!(
                    "{}, game {}, course version {}, scene {}",
                    r.date, r.game, r.version, r.scene
                ))
                .color(DIM)
                .small(),
            );
        });
}
