//! Copying text from egui to the system clipboard: selected text with Cmd+C (Ctrl+C off
//! macOS) and the copy buttons (`egui::Context::copy_text`).
//!
//! bevy_egui does both only with its `manage_clipboard` feature, which this build leaves
//! off: on Linux it would add `smithay-clipboard`, a crate not otherwise in the tree.
//! Without it the copy key never reaches egui, and egui's copied text goes nowhere: so a
//! selected address could not be copied. Here the key is passed to egui as its copy event
//! at the start of each pass, and the text egui copies goes to Bevy's clipboard
//! (`bevy::clipboard::Clipboard`, the one the screenshot key already uses), after
//! bevy_egui has read the pass's output.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiOutput, EguiPostUpdateSet, EguiPrimaryContextPass};

pub struct EguiCopyPlugin;

impl Plugin for EguiCopyPlugin {
    fn build(&self, app: &mut App) {
        // First in the pass, so the labels' selection sees the copy event this pass.
        app.add_systems(
            EguiPrimaryContextPass,
            copy_key_to_egui.before(crate::drawer::drawer_ui),
        )
        .add_systems(
            PostUpdate,
            copied_text_to_clipboard.after(EguiPostUpdateSet::ProcessOutput),
        );
    }
}

/// Whether this pass's input holds the copy key: C pressed with the command modifier
/// (Cmd on macOS, Ctrl elsewhere), and no copy event already there.
pub fn wants_copy(events: &[egui::Event]) -> bool {
    let key = events.iter().any(|e| {
        matches!(
            e,
            egui::Event::Key {
                key: egui::Key::C,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } if modifiers.command
        )
    });
    key && !events.iter().any(|e| matches!(e, egui::Event::Copy))
}

/// The texts egui asked to copy in a pass (empty ones left out).
pub fn copied_texts(commands: &[egui::OutputCommand]) -> impl Iterator<Item = &str> {
    commands.iter().filter_map(|c| match c {
        egui::OutputCommand::CopyText(t) if !t.is_empty() => Some(t.as_str()),
        _ => None,
    })
}

fn copy_key_to_egui(mut contexts: EguiContexts) -> Result {
    let ctx = contexts.ctx_mut()?;
    if ctx.input(|i| wants_copy(&i.events)) {
        ctx.input_mut(|i| i.events.push(egui::Event::Copy));
    }
    Ok(())
}

fn copied_text_to_clipboard(
    outputs: Query<&EguiOutput>,
    clipboard: Option<ResMut<bevy::clipboard::Clipboard>>,
) {
    let Some(mut clipboard) = clipboard else {
        return;
    };
    for out in &outputs {
        for text in copied_texts(&out.platform_output.commands) {
            if let Err(e) = clipboard.set_text(text.to_string()) {
                warn!("copy: the clipboard refused the text: {e:?}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_c(command: bool, pressed: bool) -> egui::Event {
        egui::Event::Key {
            key: egui::Key::C,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers {
                command,
                ..Default::default()
            },
        }
    }

    #[test]
    fn copy_key_becomes_one_copy_event() {
        assert!(wants_copy(&[key_c(true, true)]));
        assert!(
            !wants_copy(&[key_c(false, true)]),
            "C alone is the camera key"
        );
        assert!(!wants_copy(&[key_c(true, false)]), "the release");
        assert!(
            !wants_copy(&[key_c(true, true), egui::Event::Copy]),
            "already there"
        );
        assert!(!wants_copy(&[]));
    }

    #[test]
    fn only_copied_text_goes_to_the_clipboard() {
        let cmds = [
            egui::OutputCommand::CopyText("http://127.0.0.1:47777/?key=k".into()),
            egui::OutputCommand::CopyText(String::new()),
            egui::OutputCommand::OpenUrl(egui::OpenUrl::same_tab("http://x")),
        ];
        assert_eq!(
            copied_texts(&cmds).collect::<Vec<_>>(),
            ["http://127.0.0.1:47777/?key=k"]
        );
    }
}
