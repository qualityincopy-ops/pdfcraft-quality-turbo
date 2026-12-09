//! Window composition: the shell's title bar, mode bar, view rail, dock and page area.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ThemeChoice;
use craft::theme::ModeChoice;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, Outcome as _, Props as _, Show as _, ShowContainer as _};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::popover::DropVeil;
use craft::ui::runtime::env::WindowKey;
use craft::ui::shell::{AppShell, Slot, TitleBar};

use crate::panes::Place;
use crate::{PdfCraftApp, side_panels};

pub(crate) mod doc_tabs;
mod mode_bar;
pub(crate) mod view_rail;

pub(crate) const HOME_ICON: &str = "home";

/// Compose the window: title bar, mode bar, view rail and the dock, whose document panel holds the
/// pages.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    craft::ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    let modes_visible = !hidden.mode_bar(app.native_menu.is_some());
    let window_ui = !hidden.window_ui;
    let fallback_rail = window_ui && side_panels::rail_anchor(app).is_none();
    let out = AppShell::new(WindowKey::main())
        .toast_alignment(egui::Align2::CENTER_BOTTOM)
        .screen_mode(Bind::given(app.screen_mode))
        // A presentation shows the page and nothing else, so no reveal brings the bars back.
        .allow_reveal(false)
        // macOS with a right-to-left system language puts the traffic lights at the right: the title bar mirrors
        // with them, Home beside the lights and the tabs reading from the right (production 4448ee940).
        .title_follows_lights(true)
        .title_bar(|ui, _, app: &mut PdfCraftApp| title_bar(app, ui))
        .top(Slot::new("quality-session-controls").visible(window_ui), |ui, _, app: &mut PdfCraftApp| session_controls(app, ui))
        .top(Slot::new("quality-graphic-tools").visible(window_ui && cfg!(windows)), |ui, _, _app: &mut PdfCraftApp| quality_graphic_tools(ui))
        .top(Slot::new("modes").visible(modes_visible), |ui, _, app: &mut PdfCraftApp| mode_bar::show(app, ui))
        .start(
            Slot::new("view-rail-start").visible(fallback_rail && app.rail_side == craft::behavior::DockSide::Start),
            |ui, _, app: &mut PdfCraftApp| view_rail::show(app, ui),
        )
        .end(Slot::new("view-rail").visible(fallback_rail && app.rail_side == craft::behavior::DockSide::End), |ui, _, app: &mut PdfCraftApp| {
            view_rail::show(app, ui)
        })
        .body(|ui, _, app: &mut PdfCraftApp| window_body(app, ui))
        .show(ui, app);
    // PLAN: assumed `set_screen_mode(&mut self, ScreenMode)` (pdf-shell-w8)
    app.set_screen_mode(out.screen_mode);
}

/// The dock, under the veil that shows files held over the window. Files dropped on the window open as
/// documents; the Combine files tab takes its own through its veil.
fn window_body(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let mut dropped = None;
    let organize = app.active_ids().is_some_and(|(index, id)| {
        app.session.get(id).is_some_and(|doc| doc.allows_assembly()) && app.views.get(index).is_some_and(|view| view.organize)
    });
    let veil = DropVeil::new(tl!("Drop to open the files"));
    let veil = if organize { veil.positional() } else { veil };
    let _ = veil.show_with_files(ui, |ui, files| {
        if let Some(files) = files {
            dropped = Some(files.files.clone());
        }
        #[cfg(windows)]
        if !app.hidden_interface().window_ui {
            // Reserve a compact, independent area without swallowing the PDF viewport.
            let monitor_height = (ui.available_height() * 0.23).clamp(110.0, 190.0);
            egui::Panel::bottom("quality-fixed-print-monitor")
                .resizable(true)
                .default_size(monitor_height)
                .min_size(110.0)
                .show(ui, |ui| {
                    quality_print_queue(ui);
                });
        }
        side_panels::dock(app, ui);
    });
    if let Some(files) = dropped
        && !app.combine_showing()
    {
        // While the page grid shows, it takes files dropped anywhere in the window: one let go off the grid goes
        // in after the last page, as there is no gap under the pointer to say where.
        let grid = app.active_ids().filter(|(_, id)| app.session.get(*id).is_some_and(|doc| doc.allows_assembly())).map(|(index, _)| index);
        match grid.and_then(|index| app.views.get_mut(index)).filter(|view| view.organize) {
            Some(view) => view.dropped_files = Some((usize::MAX, files)),
            None => {
                let ctx = ui.ctx().clone();
                app.open_dropped(&ctx, files);
            }
        }
    }
}

/// The title bar: Home, the document tabs and Open, then the community, shortcuts, theme and
/// Preferences buttons. The window's caption buttons are the bar's own.
fn title_bar(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let out = TitleBar::new()
        .show(ui, |ui, _| {
            doc_tabs::strip(app, ui, Place::Main);
        })
        .output;
    if out.close_requested {
        app.request_quit(&ctx);
    }
}

fn session_controls(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let (theme_icon, theme_label) = match app.theme_preference {
        ModeChoice::System => ("monitor", tl!("Use system setting")),
        ModeChoice::Light => ("sun", tl!("Light gray")),
        ModeChoice::Dark => ("moon", tl!("Dark gray")),
    };
    // The button names the choice it shows; a click steps to the next one.
    let theme_label = format!("{}: {theme_label}", tl!("Display theme"));
    ui.horizontal_wrapped(|ui| {
            let home = app.active.is_none() && !app.combine_showing();
            if IconButton::new(IconId::new(HOME_ICON)).label(tl!("Home")).selected(home).show(ui).clicked() {
                app.active = None;
                app.combine_tab.focused = false;
            }
            doc_tabs::controls(app, ui);
            IconButton::command(IconId::new("circle-help"), "help.shortcuts").show(ui);
            let theme_button = IconButton::command(IconId::new(theme_icon), ThemeChoice::NextMode.command()).label(theme_label.clone()).show(ui);
            let opener = theme_button.response().clone();
            Menu::context(tl!("Appearance"), &opener).show(ui, |ui, _| {
                let appearance = CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" }));
                MenuItem::command(appearance).label(tl!("Appearance settings…")).show(ui);
            });
            IconButton::command(IconId::new("settings"), "app.preferences").show(ui);
    });
}

/// What the rail shows under the page box: the page count, or, when the current page's label is
/// not its physical number (front matter numbered i, ii, …), its position as "3/180" (#2834).
fn page_position(current: usize, count: usize, label: &str) -> String {
    let number = current.saturating_add(1).to_string();
    if label.is_empty() || label == number || current >= count { count.to_string() } else { format!("{number}/{count}") }
}

#[cfg(test)]
mod page_position_tests {
    use super::page_position;

    #[test]
    fn position_shows_only_when_the_label_is_not_the_page_number() {
        assert_eq!(page_position(0, 180, "i"), "1/180");
        assert_eq!(page_position(2, 180, "1"), "3/180");
        assert_eq!(page_position(2, 180, "3"), "180");
        assert_eq!(page_position(2, 180, ""), "180");
        assert_eq!(page_position(0, 0, "i"), "0");
        assert_eq!(page_position(usize::MAX, 3, "x"), "3");
    }
}

fn quality_graphic_tools(ui: &mut egui::Ui) {
    let key = egui::Id::new("quality-graphic-tool-error");
    ui.horizontal_wrapped(|ui| {
        ui.strong("Central gráfica");
        for (label, executable) in [
            ("Fotos 3×4", "Fotos3x4.exe"),
            ("Polaroid", "PolaroidMaker.exe"),
            ("Montador de fotos", "MontadorDeFotos.exe"),
            ("Cartões de visita", "MontadorCartoes.exe"),
        ] {
            if ui.button(label).clicked() {
                let result = launch_quality_tool(executable);
                ui.ctx().data_mut(|d| d.insert_temp(key, result.err().unwrap_or_default()));
            }
        }
    });
    let error = ui.ctx().data_mut(|d| d.get_temp::<String>(key).unwrap_or_default());
    if !error.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
            if ui.button("Fechar aviso").clicked() { ui.ctx().data_mut(|d| d.insert_temp(key, String::new())); }
        });
    }
}

#[cfg(windows)]
fn launch_quality_tool(executable: &str) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let base = current.parent().ok_or_else(|| "Pasta do PDFCraft não localizada.".to_string())?;
    let dir = base.join("QualityTools");
    let path = dir.join(executable);
    if !path.is_file() {
        return Err(format!("{} não localizado. Extraia o pacote QualityTools ao lado do pdfcraft.exe.", executable));
    }
    std::process::Command::new(&path).current_dir(&dir).spawn().map_err(|e| format!("Não foi possível abrir {}: {}", executable, e))?;
    Ok(())
}

#[cfg(not(windows))]
fn launch_quality_tool(_executable: &str) -> Result<(), String> {
    Err("Ferramentas gráficas disponíveis no Windows.".into())
}

#[cfg(windows)]
fn quality_print_queue(ui: &mut egui::Ui) {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    #[derive(Default)]
    struct Queue {
        last: Option<Instant>,
        busy: bool,
        data: Vec<serde_json::Value>,
        error: String,
    }
    let id = egui::Id::new("quality-v17-print-queue");
    let cache = ui.ctx().data_mut(|d| {
        if let Some(c) = d.get_temp::<Arc<Mutex<Queue>>>(id) { c }
        else {
            let c = Arc::new(Mutex::new(Queue::default()));
            d.insert_temp(id, c.clone());
            c
        }
    });
    let start = if let Ok(mut q) = cache.lock() {
        let due = q.last.is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        if due && !q.busy { q.busy = true; true } else { false }
    } else { false };
    if start {
        let cache = cache.clone();
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            let script = r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $jobs=@(Get-CimInstance Win32_PrintJob | Select-Object Name,Document,JobStatus,Status,Owner,PagesPrinted,TotalPages,Size,@{Name='Submitted';Expression={if($_.TimeSubmitted){$_.TimeSubmitted.ToString('dd/MM/yyyy HH:mm:ss')}}}); ConvertTo-Json -InputObject $jobs -Compress"#;
            let result = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .creation_flags(0x08000000).output()
                .map_err(|e| e.to_string()).and_then(|out| {
                    if !out.status.success() { return Err(String::from_utf8_lossy(&out.stderr).into_owned()); }
                    serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout).map_err(|e| e.to_string())
                });
            if let Ok(mut q) = cache.lock() {
                q.busy = false;
                q.last = Some(Instant::now());
                match result { Ok(data) => { q.data = data; q.error.clear(); }, Err(e) => q.error = e }
            }
            ctx.request_repaint();
        });
    }
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    let (rows, error, busy) = match cache.lock() {
        Ok(q) => (q.data.clone(), q.error.clone(), q.busy),
        Err(_) => return,
    };
    ui.horizontal(|ui| {
        ui.heading(format!("Monitor de impressão ({})", rows.len()));
        if busy { ui.spinner(); }
        if !error.is_empty() { ui.label(egui::RichText::new("Falha na consulta — dados anteriores").color(ui.visuals().error_fg_color)).on_hover_text(&error); }
    });
    ui.separator();
    let height = ui.available_height().max(24.0);
    egui::ScrollArea::vertical().id_salt("quality-fixed-jobs").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        if rows.is_empty() && error.is_empty() { ui.label(if busy { "Consultando fila do Windows…" } else { "Nenhuma impressão ativa." }); }
        for row in &rows {
            let val = |key: &str| row.get(key).filter(|v| !v.is_null()).map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).unwrap_or_else(|| "—".into());
            let name = val("Name");
            let printer = name.rsplit_once(',').map_or(name.as_str(), |(p, _)| p);
            let status = val("JobStatus");
            let status = if status == "—" { val("Status") } else { status };
            let lower = status.to_lowercase();
            let color = if lower.contains("error") || lower.contains("offline") || lower.contains("erro") {
                ui.visuals().error_fg_color
            } else if lower.contains("printing") || lower.contains("imprim") {
                egui::Color32::from_rgb(35, 160, 90)
            } else { ui.visuals().text_color() };
            ui.horizontal_wrapped(|ui| {
                ui.strong(printer);
                ui.label(egui::RichText::new(&status).color(color));
                ui.label(val("Document"));
            });
            let printed = row.get("PagesPrinted").and_then(|v| v.as_u64());
            let total = row.get("TotalPages").and_then(|v| v.as_u64()).filter(|n| *n > 0);
            if let (Some(done), Some(total)) = (printed, total) {
                let progress = (done as f32 / total as f32).clamp(0.0, 1.0);
                ui.add(egui::ProgressBar::new(progress).text(format!("{done}/{total} páginas informadas pelo Windows")));
            } else {
                ui.label("Progresso de páginas não informado pelo driver.");
            }
            ui.separator();
        }
    });
}
