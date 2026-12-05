from pathlib import Path
import os
root = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo"))) / "git" / "checkouts"
paths = list(root.glob("craft-libs-*/6afe03f*/crates/print/src/ui/dialog.rs"))
if len(paths) != 1:
    raise SystemExit(f"Expected pinned print dialog: {paths}")
p = paths[0]
s = p.read_text(encoding="utf-8")
old = """                Text::new(sheet.readout.clone()).show(ui);
                for note in &sheet.notes {
                    Text::new(note.clone()).shade(Shade::Muted).show(ui);
                }"""
new = """                if !document {
                    Text::new(sheet.readout.clone()).show(ui);
                    for note in &sheet.notes {
                        Text::new(note.clone()).shade(Shade::Muted).show(ui);
                    }
                }"""
if old not in s: raise SystemExit("Print preview changed")
s = s.replace(old, new)
old = """        if !document {
            form = form.extra_buttons([FooterButton::new(words.done.clone(), DialogRole::Other)]);
        }"""
new = """        if !document {
            form = form.extra_buttons([FooterButton::new(words.done.clone(), DialogRole::Other)]);
        } else {
            let size = ui.ctx().content_rect().size() - egui::vec2(24.0, 24.0);
            form = form.shaped(move |dialog| dialog.resizable(true).overlay(|overlay| overlay.size(size)));
        }"""
if old not in s: raise SystemExit("Print form changed")
s = s.replace(old, new)
p.write_text(s, encoding="utf-8")
