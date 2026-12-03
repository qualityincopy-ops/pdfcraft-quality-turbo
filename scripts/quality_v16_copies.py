"""Patch the pinned Craft print panel before compiling Quality Turbo."""
from pathlib import Path
import os
root = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "git" / "checkouts"
paths = list(root.glob("craft-libs-*/6afe03f/crates/print/src/ui/panel.rs"))
if not paths:
    paths = list(root.glob("craft-libs-*/6afe03f*/crates/print/src/ui/panel.rs"))
if len(paths) != 1:
    raise SystemExit(f"Expected exactly one pinned print panel, found {paths}")
p = paths[0]
s = p.read_text(encoding="utf-8")
old = """                    if let Some(copies) = copies_field(&words.copies, now.copies).enabled(free).show(ui).value().copied().flatten() {
                        now.copies = (copies.round() as u32).clamp(1, MOST_COPIES);
                    }"""
new = """                    quality_click_only_copies(ui, &mut now.copies, free);"""
marker = "fn quality_click_only_copies("
if marker not in s:
    if s.count(old) != 1:
        raise SystemExit("Pinned copies field changed; refusing to compile unpatched")
    s = s.replace(old, new)
    s += r'''

// A plain text editor, entered only by a real pointer click. No numeric
// wheel/drag handler exists here, so the parent scroll area owns the wheel.
fn quality_click_only_copies(ui: &mut Ui, copies: &mut u32, enabled: bool) {
    let id = ui.id().with("quality-v16-copies-text");
    let state = id.with("editing");
    let buffer = id.with("buffer");
    let mut editing = ui.ctx().data_mut(|d| d.get_temp::<bool>(state).unwrap_or(false));
    if !enabled { editing = false; }
    if !editing {
        let response = ui.add_enabled(enabled, egui::Button::new(copies.to_string()).min_size(egui::vec2(88.0, 24.0)));
        if response.clicked() && ui.input(|i| i.pointer.any_released()) {
            ui.ctx().data_mut(|d| {
                d.insert_temp(state, true);
                d.insert_temp(buffer, copies.to_string());
            });
            ui.memory_mut(|m| { m.surrender_focus(response.id); m.request_focus(id); });
            ui.ctx().request_repaint();
        } else {
            ui.memory_mut(|m| m.surrender_focus(response.id));
            ui.memory_mut(|m| m.surrender_focus(id));
            ui.ctx().data_mut(|d| d.insert_temp(state, false));
        }
        return;
    }
    let mut text = ui.ctx().data_mut(|d| d.get_temp::<String>(buffer).unwrap_or_else(|| copies.to_string()));
    let response = ui.add(egui::TextEdit::singleline(&mut text).id(id).desired_width(88.0).horizontal_align(egui::Align::Center));
    if response.changed() {
        text.retain(|c| c.is_ascii_digit());
        if let Ok(n) = text.parse::<u32>() {
            *copies = n.clamp(1, MOST_COPIES);
        }
    }
    let finish = response.lost_focus() || !response.has_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
    if finish {
        ui.memory_mut(|m| m.surrender_focus(id));
        ui.ctx().data_mut(|d| d.insert_temp(state, false));
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(buffer, text));
    }
}
'''
    p.write_text(s, encoding="utf-8")
print("Quality V16 click-only copies field applied:", p)
