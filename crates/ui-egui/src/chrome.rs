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
use craft::ui::shell::{AppShell, Slot, SlotSize, TitleBar};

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
        .bottom(Slot::new("quality-fixed-print-monitor").size(SlotSize::Content).visible(window_ui && cfg!(windows)), |ui, _, _app: &mut PdfCraftApp| {
            #[cfg(windows)]
            quality_print_queue(ui);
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
        printers: Vec<serde_json::Value>,
        jobs: Vec<serde_json::Value>,
        error: String,
    }
    let id = egui::Id::new("quality-v33-printer-monitor");
    let cache = ui.ctx().data_mut(|d| {
        if let Some(c) = d.get_temp::<Arc<Mutex<Queue>>>(id) { c }
        else {
            let c = Arc::new(Mutex::new(Queue::default()));
            d.insert_temp(id, c.clone());
            c
        }
    });
    let start = if let Ok(mut q) = cache.lock() {
        let due = q.last.is_none_or(|t| t.elapsed() >= Duration::from_secs(2));
        if due && !q.busy { q.busy = true; true } else { false }
    } else { false };
    if start {
        let cache = cache.clone();
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            use std::io::Read;
            use std::process::Stdio;
            let script = r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $p=@(Get-CimInstance Win32_Printer | Select-Object Name,DriverName,WorkOffline,PrinterStatus,ExtendedPrinterStatus,DetectedErrorState); $j=@(Get-CimInstance Win32_PrintJob | Select-Object Name,Document,JobStatus,Status,PagesPrinted,TotalPages); ConvertTo-Json -InputObject @{printers=$p;jobs=$j} -Depth 4 -Compress"#;
            let result = (|| -> Result<serde_json::Value, String> {
                let mut child = std::process::Command::new("powershell.exe")
                    .args(["-NoProfile", "-NonInteractive", "-Command", script])
                    .stdout(Stdio::piped()).stderr(Stdio::piped())
                    .creation_flags(0x08000000).spawn().map_err(|e| e.to_string())?;
                let mut stdout = child.stdout.take().ok_or("stdout indisponível")?;
                let mut stderr = child.stderr.take().ok_or("stderr indisponível")?;
                let out = std::thread::spawn(move || { let mut b=Vec::new(); stdout.read_to_end(&mut b).map(|_| b) });
                let err = std::thread::spawn(move || { let mut b=Vec::new(); stderr.read_to_end(&mut b).map(|_| b) });
                let deadline = Instant::now()+Duration::from_secs(10);
                let status = loop {
                    if let Some(status)=child.try_wait().map_err(|e| e.to_string())? { break status; }
                    if Instant::now()>=deadline { let _=child.kill(); let _=child.wait(); return Err("Tempo limite da consulta ao Windows".into()); }
                    std::thread::sleep(Duration::from_millis(50));
                };
                let out=out.join().map_err(|_|"Falha na leitura")?.map_err(|e|e.to_string())?;
                let err=err.join().map_err(|_|"Falha na leitura")?.map_err(|e|e.to_string())?;
                if !status.success() { return Err(String::from_utf8_lossy(&err).into_owned()); }
                serde_json::from_slice(&out).map_err(|e|e.to_string())
            })();
            if let Ok(mut q) = cache.lock() {
                q.busy = false;
                q.last = Some(Instant::now());
                match result {
                    Ok(data) => {
                        if let (Some(p),Some(j))=(data.get("printers").and_then(|v|v.as_array()),data.get("jobs").and_then(|v|v.as_array())) {
                            q.printers=p.clone(); q.jobs=j.clone(); q.error.clear();
                        } else { q.error="Resposta incompleta do Windows".into(); }
                    }
                    Err(e) => q.error=e,
                }
            }
            ctx.request_repaint();
        });
    }
    ui.ctx().request_repaint_after(Duration::from_secs(1));
    let (mut printers, jobs, error, busy) = match cache.lock() {
        Ok(q) => (q.printers.clone(), q.jobs.clone(), q.error.clone(), q.busy),
        Err(_) => return,
    };
    printers.sort_by_key(|p|p.get("Name").and_then(|v|v.as_str()).unwrap_or("").to_lowercase());
    let groups: Vec<_> = printers.iter().map(|p| {
        let name=p.get("Name").and_then(|v|v.as_str()).unwrap_or("Impressora");
        let matched: Vec<_>=jobs.iter().filter(|j|j.get("Name").and_then(|v|v.as_str()).and_then(|n|n.rsplit_once(',')).is_some_and(|(n,_)|n.trim().eq_ignore_ascii_case(name))).collect();
        let status=quality_monitor_status(p,&matched,!error.is_empty());
        (name,matched,status)
    }).collect();
    let free=groups.iter().filter(|g|g.2=="Livre").count();
    let occupied=groups.iter().filter(|g|matches!(g.2,"Imprimindo"|"Ocupada")).count();
    ui.horizontal_wrapped(|ui| {
        ui.heading(format!("Impressoras ({})",groups.len()));
        ui.label(format!("{free} livres | {occupied} ocupadas | {} outras",groups.len()-free-occupied));
        if busy { ui.spinner(); }
        if !error.is_empty() { ui.label(egui::RichText::new("Consulta falhou — estado não confirmado").color(ui.visuals().error_fg_color)).on_hover_text(&error); }
    });
    ui.separator();
    // Bounded shell slot: keep the PDF viewport separate.
    let height=120.0_f32.min((ui.available_height()-8.0).max(24.0));
    egui::ScrollArea::vertical().id_salt("quality-fixed-jobs").max_height(height).auto_shrink([false,false]).show(ui,|ui|{
        if groups.is_empty() { ui.label(if busy {"Identificando impressoras do Windows…"} else {"Nenhuma impressora identificada."}); }
        for (name,matched,status) in &groups {
            let color=match *status {
                "Livre"=>if ui.visuals().dark_mode {egui::Color32::from_rgb(85,215,125)} else {egui::Color32::from_rgb(0,115,45)},
                "Imprimindo"|"Ocupada"=>if ui.visuals().dark_mode {egui::Color32::from_rgb(255,195,80)} else {egui::Color32::from_rgb(155,90,0)},
                "Offline"|"Erro"|"Pausada"=>ui.visuals().error_fg_color,
                _=>ui.visuals().text_color(),
            };
            ui.horizontal_wrapped(|ui|{
                ui.strong(*name);
                ui.label(egui::RichText::new(*status).strong().color(color));
                if !matched.is_empty(){ui.label(format!("{} trabalho(s)",matched.len()));}
            });
            for job in matched {
                let doc=job.get("Document").and_then(|v|v.as_str()).unwrap_or("Documento");
                ui.label(doc);
                if let (Some(done),Some(total))=(job.get("PagesPrinted").and_then(|v|v.as_u64()),job.get("TotalPages").and_then(|v|v.as_u64()).filter(|n|*n>0)){
                    ui.add(egui::ProgressBar::new((done as f32/total as f32).clamp(0.0,1.0)).text(format!("{done}/{total} páginas")));
                }
            }
            ui.separator();
        }
    });
}

#[cfg(windows)]
fn quality_monitor_status(p:&serde_json::Value,jobs:&[&serde_json::Value],stale:bool)->&'static str{
    if stale{return "Desconhecido";}
    let status=p.get("PrinterStatus").and_then(|v|v.as_u64()).unwrap_or(0);
    let extended=p.get("ExtendedPrinterStatus").and_then(|v|v.as_u64()).unwrap_or(0);
    let detected=p.get("DetectedErrorState").and_then(|v|v.as_u64()).unwrap_or(0);
    if p.get("WorkOffline").and_then(|v|v.as_bool())==Some(true)||status==7||extended==7||detected==9{return "Offline";}
    if extended==8{return "Pausada";}
    if matches!(detected,4|6|7|8|10|11|12|13)||matches!(extended,9|11){return "Erro";}
    for j in jobs{
        let s=j.get("JobStatus").and_then(|v|v.as_str()).unwrap_or("").to_lowercase();
        if s.contains("error")||s.contains("offline")||s.contains("erro"){return "Erro";}
        if s.contains("paused")||s.contains("paus"){return "Pausada";}
    }
    if status==4||extended==4||jobs.iter().any(|j|j.get("JobStatus").and_then(|v|v.as_str()).is_some_and(|s|s.to_lowercase().contains("printing"))){return "Imprimindo";}
    if !jobs.is_empty()||matches!(status,5|6)||matches!(extended,5|6|10|16){return "Ocupada";}
    if status==3||extended==3{return "Livre";}
    "Desconhecido"
}

#[cfg(all(windows,test))]
#[test]
fn quality_monitor_keeps_idle_printers_and_distinguishes_busy_offline(){
    let idle=serde_json::json!({"PrinterStatus":3,"WorkOffline":false});
    let job=serde_json::json!({"JobStatus":"Printing"});
    assert_eq!(quality_monitor_status(&idle,&[],false),"Livre");
    assert_eq!(quality_monitor_status(&idle,&[&job],false),"Imprimindo");
    assert_eq!(quality_monitor_status(&serde_json::json!({"WorkOffline":true}),&[],false),"Offline");
    assert_eq!(quality_monitor_status(&idle,&[],true),"Desconhecido");
}
