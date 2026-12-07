from pathlib import Path
import os
root=Path(os.environ.get("CARGO_HOME",str(Path.home()/".cargo")))/"git"/"checkouts"
paths=list(root.glob("craft-libs-*/6afe03f*/crates/print/src/lib.rs"))
if len(paths)!=1: raise SystemExit(f"Expected pinned craft-print: {paths}")
p=paths[0]
s=p.read_text(encoding="utf-8")
s += r'''
#[cfg(windows)]
pub use windows::{quality_quick_options, quality_quick_apply};
'''
p.write_text(s,encoding="utf-8")
p=p.with_name("windows.rs")
s=p.read_text(encoding="utf-8")
s += r'''

fn quality_id(name: &OwnedName) -> String {
    format!("{}|{}", name.namespace_ref().unwrap_or(""), name.local_name)
}
fn quality_group(feature: &PrintFeature) -> Option<(&'static str, &'static str)> {
    match feature.name.local_name.as_str() {
        "JobInputBin" | "DocumentInputBin" | "PageInputBin" => Some(("source", "Origem do papel")),
        "PageMediaType" => Some(("media", "Tipo de papel")),
        "PageOutputQuality" => Some(("quality", "Qualidade")),
        _ => None,
    }
}
fn quality_state(device: &PrinterDevice, previous: Option<&crate::DriverSettings>) -> Result<(PrintCapabilities, PrintTicketDocument), Error> {
    let dm = match previous.filter(|s| s.printer() == device.name()) {
        Some(s) => s.dev_mode().clone(),
        None => rgb::default_settings(device.name()).map_err(spool_error)?,
    };
    let ticket = PrintTicket::from_dev_mode(device, dm.as_bytes()).map_err(spool_error)?;
    let xml = PrintCapabilities::fetch_xml_for_ticket(device, Some(&ticket)).map_err(spool_error)?;
    let caps = PrintCapabilities { document: PrintCapabilitiesDocument::parse_from_bytes(xml).map_err(spool_error)? };
    let doc = PrintTicketDocument::parse_from_bytes(ticket.get_xml().to_vec()).map_err(spool_error)?;
    Ok((caps, doc))
}
pub fn quality_quick_options(printer: &str, previous: Option<&crate::DriverSettings>) -> Vec<crate::PrinterOption> {
    let _guard = print_ticket_provider();
    let Ok(devices) = PrinterDevice::all() else { return Vec::new(); };
    let Some(device) = devices.into_iter().find(|d| d.name() == printer) else { return Vec::new(); };
    let Ok((caps, doc)) = quality_state(&device, previous) else { return Vec::new(); };
    let mut result = Vec::<crate::PrinterOption>::new();
    for f in &caps.document.features {
        let Some((group, label)) = quality_group(f) else { continue; };
        if result.iter().any(|o| o.group == group) { continue; }
        let key = quality_id(&f.name);
        let current = doc.features.iter().find(|x| quality_id(&x.name) == key)
            .and_then(|x| x.options.first()).and_then(|x| x.name.as_ref()).map(quality_id);
        let mut choices = Vec::new();
        for o in &f.options {
            let Some(name) = &o.name else { continue; };
            if !o.parameters_dependent().is_empty() { continue; }
            let caption = o.properties.iter().find(|p| p.name.local_name == "DisplayName")
                .and_then(|p| p.value.as_ref()).and_then(|v| v.string()).unwrap_or(&name.local_name);
            choices.push((quality_id(name), caption.to_owned()));
        }
        if choices.is_empty() { continue; }
        let default = current.filter(|k| choices.iter().any(|(id,_)| id == k)).unwrap_or_else(|| {
            choices.insert(0, (String::new(), "Configuração atual do driver".into()));
            String::new()
        });
        result.push(crate::PrinterOption { key, label: label.into(), group: group.into(), choices, default });
    }
    result
}
pub fn quality_quick_apply(printer: &str, previous: Option<&crate::DriverSettings>, key: &str, value: &str) -> Result<crate::DriverSettings, Error> {
    let _guard = print_ticket_provider();
    let device = select_device(PrinterDevice::all().map_err(spool_error)?, Some(printer), None)?;
    let (caps, mut doc) = quality_state(&device, previous)?;
    let feature = caps.document.features.iter().find(|f| quality_group(f).is_some() && quality_id(&f.name) == key)
        .ok_or_else(|| spool_error("Opção indisponível nesta impressora"))?;
    let option = feature.options.iter().find(|o| o.name.as_ref().is_some_and(|n| quality_id(n) == value) && o.parameters_dependent().is_empty())
        .ok_or_else(|| spool_error("Valor indisponível no driver"))?;
    let mut updated = feature.clone();
    updated.options = vec![option.clone()];
    updated.properties.clear();
    doc.features.retain(|f| quality_id(&f.name) != key);
    doc.features.push(updated);
    let mut builder = PrintTicketBuilder::new(&device).map_err(spool_error)?;
    builder.merge(PrintTicket::from(doc)).map_err(spool_error)?;
    let ticket = builder.build().map_err(spool_error)?;
    let bytes = ticket.to_dev_mode(&device).map_err(spool_error)?;
    let whole = crate::whole_dev_mode(bytes).ok_or_else(|| spool_error("Configuração inválida do driver"))?;
    let dm = rgb::DevMode::from_bytes(whole).map_err(spool_error)?;
    let verified = PrintTicket::from_dev_mode(&device, dm.as_bytes()).map_err(spool_error)?;
    let verified = PrintTicketDocument::parse_from_bytes(verified.get_xml().to_vec()).map_err(spool_error)?;
    if !verified.features.iter().any(|f| quality_id(&f.name) == key && f.options.iter().any(|o| o.name.as_ref().is_some_and(|n| quality_id(n) == value))) {
        return Err(spool_error("O driver não aceitou a configuração selecionada. Use Propriedades."));
    }
    Ok(crate::DriverSettings::new(printer, dm))
}
'''
p.write_text(s,encoding="utf-8")
p=p.parent/"ui"/"dialog.rs"
s=p.read_text(encoding="utf-8")
old="        let shown = form.show(ui, |ui, form, values| {"
new="""        let shown = form.show(ui, |ui, form, values| {
            if document {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                ui.spacing_mut().interact_size.y = 24.0;
                ui.spacing_mut().button_padding.y = 2.0;
            }"""
if old not in s: raise SystemExit("Print layout changed")
p.write_text(s.replace(old,new),encoding="utf-8")
