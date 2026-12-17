"""Apply V38 to the locked V36 adapter output, refusing unknown source layouts."""
from pathlib import Path
import os
root = Path(os.environ.get("CARGO_HOME", str(Path.home()/".cargo")))/"git"/"checkouts"
wp, = root.glob("winprint*-*/8ae097e*/src/printer/win_pdf.rs")
native, = root.glob("craft-libs-*/6afe03f*/crates/print/src/windows.rs")
event = wp.parent.parent/"utils"/"print_completion_source.rs"
lib = native.with_name("lib.rs")
def patch(file, *pairs):
    s = file.read_text(encoding="utf8")
    for old,new in pairs:
        if s.count(old)!=1: raise RuntimeError((file, old[:90], s.count(old)))
        s=s.replace(old,new)
    file.write_text(s,encoding="utf8")

# Observe the existing job's first nonzero ID, without polling queues.
patch(event,("pub struct PrintCompletionSource {", """pub struct PrintCompletionSource {
    observed: Arc<std::sync::OnceLock<(u32, std::time::Instant)>>,"""),
("state: Arc::new((Mutex::new(None), Condvar::new())),","""state: Arc::new((Mutex::new(None), Condvar::new())),
            observed: Arc::default(),"""),
("state: self.state.clone(),","""state: self.state.clone(),
            observed: self.observed.clone(),"""),
("pub struct PrintCompletionWaiter {","""pub struct PrintCompletionWaiter {
    pub(crate) observed: Arc<std::sync::OnceLock<(u32, std::time::Instant)>>,"""),
("        let result = match status.Completion {","""        if status.JobId != 0 {
            let _ = self.observed.set((status.JobId, std::time::Instant::now()));
        }
        let result = match status.Completion {"""))

patch(wp,("self.print_with_sheets(path, options, progress, |_, _| Ok(None))",
"""self.print_with_sheets(path, options, progress, |_, _| Ok(None), None, &std::sync::OnceLock::new())"""),
("mut replacement: impl FnMut(u32, u32) -> std::io::Result<Option<std::path::PathBuf>>,","""mut replacement: impl FnMut(u32, u32) -> std::io::Result<Option<Vec<u8>>>,
        source: Option<&[u8]>,
        observed: &std::sync::OnceLock<(u32, std::time::Instant)>,"""),
("let pdf_document = load_document(path)?;", """let stamp = context.completion_waiter.observed.clone();
            let pdf_document = match source {
                Some(bytes) => load_bytes(bytes, path)?,
                None => load_document(path)?,
            };"""),
("""                let replacement_path = replacement(i, page_count)
                    .map_err(WinPdfPrinterError::InvalidPath)?;
                let replacement_doc = replacement_path.as_deref().map(load_document).transpose()?;""",
"""                let tmp = path.with_file_name(format!("sheet-{i}.pdf"));
                let replacement_doc = replacement(i, page_count)
                    .map_err(WinPdfPrinterError::InvalidPath)?
                    .map(|data| load_bytes(&data, &tmp)).transpose()?;"""),
("""                if let Some(tmp) = replacement_path {
                    let _ = std::fs::remove_file(tmp);
                }""",""),
("        context.close_and_wait()?;", """        let observed_job = context.completion_waiter.observed.clone();
        context.close_and_wait()?;
        if let Some(stamp) = observed_job.get() { let _ = observed.set(*stamp); }"""),
("            let stamp = context.completion_waiter.observed.clone();\n",""),
("fn load_document(path: &Path)", """// Never retry a print job. Only opening the input may fall back to a private file.
fn memory_document(bytes: &[u8]) -> windows::core::Result<PdfDocument> {
    use windows::core::Interface;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    let stream: IRandomAccessStream = InMemoryRandomAccessStream::new()?.cast()?;
    let output = stream.GetOutputStreamAt(0)?;
    for chunk in bytes.chunks(4 << 20) {
        let writer = DataWriter::new()?;
        writer.WriteBytes(chunk)?;
        let buffer = writer.DetachBuffer()?;
        let op = output.WriteAsync(&buffer)?;
        let start = std::time::Instant::now();
        while op.Status()?.0 == 0 {
            if start.elapsed().as_secs() >= 5 {
                let _ = op.Cancel();
                return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
            }
            std::thread::yield_now();
        }
        if op.GetResults()? as usize != chunk.len() {
            return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
        }
    }
    drop(output);
    stream.Seek(0)?;
    PdfDocument::LoadFromStreamAsync(&stream)?.join()
}

fn load_bytes(bytes: &[u8], path: &Path) -> Result<PdfDocument, WinPdfPrinterError> {
    use std::io::Write;
    let budget_mb = std::env::var("PDFCRAFT_TURBO_WORK_MB").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(6144).clamp(256, 10240);
    let memory_limit = (budget_mb.saturating_mul(1 << 20) / 4).min(1024 << 20);
    if bytes.len() <= memory_limit && std::env::var_os("PDFCRAFT_FILE_STREAM").is_none()
    {
        if let Ok(doc) = memory_document(bytes) { return Ok(doc); }
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)
        .map_err(WinPdfPrinterError::InvalidPath)?;
    file.write_all(bytes).map_err(WinPdfPrinterError::InvalidPath)?;
    drop(file);
    load_document(path)
}

fn load_document(path: &Path)"""))

patch(native,("|| repeat.is_some() || job.copies != 1", "|| repeat.is_some()"),("pub(crate) fn two_sided_named(name: &str) -> Option<bool> {\n    PrinterDevice::all().ok()?.iter().find(|d| d.name() == name).and_then(two_sided)",
"""pub(crate) fn two_sided_named(name: &str) -> Option<bool> {
    named_device(name).as_ref().and_then(two_sided)"""),
("PrinterDevice::all().ok()?.iter().find(|d| d.name() == name)?.is_xps_driver().ok()", "named_device(name)?.is_xps_driver().ok()"),
("let device = select_device(PrinterDevice::all().map_err(spool_error)?, job.printer.as_deref(), default_printer().as_deref())?;",
"""let device = match job.printer.as_deref() {
        Some(name) => named_device(name).ok_or_else(|| spool_error(format!("Impressora indisponível: {name}")))?,
        None => select_device(PrinterDevice::all().map_err(spool_error)?, None, default_printer().as_deref())?,
    };
    let observed = std::sync::OnceLock::new();
    let stamp = &observed;"""),
("""        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(written)?;
        file.write_all(updated.as_deref().unwrap_or(pdf)).map_err(written)?;
        drop(file);""", """        let data = updated.as_deref().unwrap_or(pdf);
        let memory = jobs == 1 && data.len() <= 64 << 20 && std::env::var_os("PDFCRAFT_FILE_STREAM").is_none();
        if !memory {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(written)?;
            file.write_all(data).map_err(written)?;
            drop(file);
        }"""),
("""                    let Some(data) = next(index as usize, total as usize)? else { return Ok(None) };
                    let target = path.with_file_name(format!("sheet-{index}.pdf"));
                    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
                    file.write_all(&data)?;
                    drop(file);
                    Ok(Some(target))
                })""","""                    next(index as usize, total as usize)
                }, memory.then_some(data), stamp)"""),
("    Ok(match result? {\n        (Some(repeat),", """    let mut summary = match result? {
        (Some(repeat),"""),
('        _ => format!("spooled {count} sheet(s)"),\n    })', '''        _ => format!("spooled {count} sheet(s)"),
    };
    if let Some((id, when)) = observed.get() {
        ACTIVE.with(|a| {
            if let Some((start, before, _)) = a.borrow().as_ref() {
                let seconds = (*before + when.saturating_duration_since(*start)).as_secs_f64();
                summary.push_str(&format!(" · ID Windows {id} em {seconds:.2} s"));
            }
        });
    }
    Ok(summary)'''))
with native.open("a",encoding="utf8") as f: f.write('''
type ActivePrint = (std::time::Instant, std::time::Duration, Option<PrinterDevice>);
thread_local! {
    static ACTIVE: std::cell::RefCell<Option<ActivePrint>> = const { std::cell::RefCell::new(None) };
}
pub struct PrintScope(Option<ActivePrint>, std::marker::PhantomData<std::rc::Rc<()>>);
impl Drop for PrintScope {
    fn drop(&mut self) { ACTIVE.with(|a| { a.replace(self.0.take()); }); }
}
pub fn begin_print(before: std::time::Duration) -> PrintScope {
    PrintScope(ACTIVE.with(|a| a.replace(Some((std::time::Instant::now(), before, None)))), std::marker::PhantomData)
}
fn named_device(name: &str) -> Option<PrinterDevice> {
    if let Some(device) = ACTIVE.with(|a| a.borrow().as_ref()?.2.as_ref().filter(|p| p.name() == name).cloned()) {
        return Some(device);
    }
    let device = PrinterDevice::all().ok()?.into_iter().find(|p| p.name() == name)?;
    ACTIVE.with(|a| { if let Some(job) = a.borrow_mut().as_mut() { job.2 = Some(device.clone()); } });
    Some(device)
}
''')
with lib.open("a",encoding="utf8") as f: f.write('\n#[cfg(windows)]\npub use windows::{begin_print, PrintScope};\n')
with wp.open("a",encoding="utf8") as f: f.write("""
impl WinPdfPrinter {
    /// Test the memory stream using Windows.Data.Pdf without creating a printer job.
    pub fn check_memory_pdf(bytes: &[u8]) -> windows::core::Result<u32> {
        let _com = crate::utils::com::ComInitializer::new();
        memory_document(bytes)?.PageCount()
    }
}
""")
with lib.open("a",encoding="utf8") as f: f.write("""
#[cfg(windows)]
pub fn memory_pdf_pages(bytes: &[u8]) -> Option<u32> {
    winprint::printer::WinPdfPrinter::check_memory_pdf(bytes).ok()
}
""")
