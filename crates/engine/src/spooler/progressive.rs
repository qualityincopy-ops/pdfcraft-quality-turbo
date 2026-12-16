//! A single Windows print job can read its vector sheets immediately. Only the sheets
//! requiring GDI transparency conversion wait for an opaque replacement. Each lane
//! keeps its own renderer, a bounded queue and at most one sheet under construction.
use super::{Arc, Dict, FLATTEN_DPI, MAX_FLATTENED_BYTES, Object, PageRenderer, Picture, RenderConfig, SaveOptions, Stream, sheet_picture, write_full};
use pdfcraft_cos::Document;
use std::io;

type PageResult = io::Result<Option<Vec<u8>>>;
type Next<'a> = dyn FnMut(usize, usize) -> PageResult + Send + 'a;

fn error() -> io::Error {
    io::Error::other("Falha ao preparar a página.")
}

// The UI imposes a fresh sheet with origin (0,0), no inherited transform or annotations.
// Do not replace rotated, cropped or differently oriented sheets on this path.
pub(super) fn plan(bytes: Arc<Vec<u8>>) -> Option<(usize, Vec<usize>, (f64, f64))> {
    let doc = Document::open(bytes).ok()?;
    let pages = pdfcraft_model::pages(&doc);
    let size = pages.first()?.display_size(&doc);
    let media = pages.first()?.dict.get(b"MediaBox")?;
    if pages.iter().any(|page| {
        page.display_size(&doc) != size || page.dict.get(b"MediaBox") != Some(media)
            || [b"CropBox".as_slice(), b"Rotate", b"UserUnit", b"Annots"].iter().any(|key| page.dict.contains(key))
    }) {
        return None;
    }
    let array = media.as_array()?;
    if array.len() != 4 || array[0].as_f64()? != 0.0 || array[1].as_f64()? != 0.0 {
        return None;
    }
    let indices = pdfcraft_preflight::transparent_page_indices(&doc, &pages);
    Some((pages.len(), indices, size))
}

fn encode(picture: Picture, size: (f64, f64)) -> Option<Vec<u8>> {
    let mut doc = Document::new_empty();
    let pages = doc.get(doc.root()?).as_dict()?.reference(b"Pages")?;
    let mut images = Dict::new();
    for (name, image) in picture.tiles {
        images.set(name, Object::Ref(doc.add(Object::Stream(image))));
    }
    let mut resources = Dict::new();
    resources.set("XObject", Object::Dict(images));
    let content = doc.add(Object::Stream(Stream::flate(Dict::new(), &picture.content)));
    let mut page = Dict::new();
    page.set("Type", Object::name("Page"));
    page.set("Parent", Object::Ref(pages));
    page.set("MediaBox", Object::Array([0.0, 0.0, size.0, size.1].map(Object::Real).to_vec()));
    page.set("Resources", Object::Dict(resources));
    page.set("Contents", Object::Ref(content));
    let child = doc.add(Object::Dict(page));
    doc.update_dict(pages, |dict| {
        dict.set("Count", Object::Int(1));
        dict.set("Kids", Object::Array(vec![Object::Ref(child)]));
    }).ok()?;
    write_full(&doc, &SaveOptions::default()).ok()
}

// Allow at most 1/16 of the work estimate (512 MiB ceiling) for queued PDFs.
// Count four bytes per output pixel and a margin for PDF objects. No up-front allocation.
pub(super) fn depth(size: (f64, f64), dpi: f64, workers: usize, budget: usize) -> usize {
    let scale = super::flatten_scale(size.0, size.1, dpi);
    let pixels = (size.0 * scale).ceil() * (size.1 * scale).ceil();
    if !pixels.is_finite() || pixels <= 0.0 { return 1; }
    let estimated = ((pixels * 4.0) as usize).saturating_add(1 << 20);
    ((budget / 16).min(512 << 20) / workers.max(1) / estimated).clamp(1, 3)
}

pub(super) fn stream<T>(
    bytes: Arc<Vec<u8>>, count: usize, indices: &[usize], size: (f64, f64), workers: usize, dpi: f64,
    send: impl FnOnce(&mut Next<'_>) -> io::Result<T>,
) -> io::Result<T> {
    std::thread::scope(|scope| {
        let capacity = depth(size, dpi, workers, crate::quality_turbo::work_budget());
        let mut lanes = Vec::new();
        for lane in 0..workers {
            let (tx, rx) = std::sync::mpsc::sync_channel(capacity);
            let input = bytes.clone();
            std::thread::Builder::new().name(format!("Print {lane}")).spawn_scoped(scope, move || {
                let Ok(doc) = Document::open(input.clone()) else { return };
                let pages = pdfcraft_model::pages(&doc);
                let mut renderer = PageRenderer::new(input, RenderConfig { for_print: true, ..Default::default() });
                if pages.len() != count || renderer.page_count() != count { return; }
                for &i in indices.iter().skip(lane).step_by(workers) {
                    let Some(page) = pages.get(i) else { return };
                    let mut budget = MAX_FLATTENED_BYTES;
                    let Some(pic) = sheet_picture(&doc, &mut renderer, page, i, dpi, &mut budget) else { return };
                    let Some(pdf) = encode(pic, page.display_size(&doc)) else { return };
                    if tx.send((i, pdf)).is_err() { return; }
                }
            })?;
            lanes.push(rx);
        }
        let mut expected = 0;
        let mut position = 0;
        let result = send(&mut |i, total| {
            if total != count || i != expected || i >= count { return Err(error()); }
            expected += 1;
            if indices.get(position) != Some(&i) { return Ok(None); }
            let rx = lanes.get_mut(position % workers).ok_or_else(error)?;
            let (index, data) = rx.recv().map_err(|_| error())?;
            if index != i { return Err(error()); }
            position += 1;
            Ok(Some(data))
        });
        // Disconnect before scope joins, including early errors from the driver.
        drop(lanes);
        let value = result?;
        if expected != count || position != indices.len() { return Err(error()); }
        Ok(value)
    })
}

#[cfg(windows)]
pub fn submit(
    bytes: Arc<Vec<u8>>, job: &crate::print::spool::Job, progress: &mut dyn FnMut(usize, usize),
) -> Result<String, String> {
    use crate::print::spool;
    let Some((count, indices, size)) = plan(bytes.clone()) else {
        let flat = super::flattened(bytes.clone(), FLATTEN_DPI);
        return spool::submit_with_progress(flat.as_deref().unwrap_or(&bytes), job, progress).map_err(|e| e.to_string());
    };
    if indices.is_empty() {
        return spool::submit_with_progress(&bytes, job, progress).map_err(|e| e.to_string());
    }
    let workers = crate::quality_turbo::workers(indices.len(), (768usize << 20).saturating_add(bytes.len()));
    stream(bytes.clone(), count, &indices, size, workers, FLATTEN_DPI, |next| {
        spool::submit_progressive(&bytes, job, progress, next, indices.len() == count).map_err(|e| io::Error::other(e.to_string()))
    }).map_err(|e| format!("{e} Confira a fila antes de reenviar."))
}
