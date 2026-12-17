"""V40: use PDFium's in-memory GDI/EMF printer for selected Konica and Epson queues.
Prepared sheet geometry and the validated vendor PrintTicket still come from craft-print.
"""
from pathlib import Path
import os
root=Path(os.environ.get("CARGO_HOME",str(Path.home()/".cargo")))/"git"/"checkouts"
wp,=root.glob("winprint*-*/8ae097e*/src/printer/pdfium.rs")
native,=root.glob("craft-libs-*/6afe03f*/crates/print/src/windows.rs")
manifest=native.parent.parent/"Cargo.toml"
lib=native.with_name("lib.rs")
def patch(p,*pairs):
 s=p.read_text(encoding="utf-8")
 for old,new in pairs:
  if s.count(old)!=1: raise RuntimeError((str(p),old[:90],s.count(old)))
  s=s.replace(old,new)
 p.write_text(s,encoding="utf-8")
patch(manifest,('rev = "8ae097ef941b432b0e7671b1ec3a506800e65e57", default-features = false }','rev = "8ae097ef941b432b0e7671b1ec3a506800e65e57", default-features = false, features = ["pdfium"] }'))
patch(wp,('        unsafe {\n            let dev_mode = options','''        self.print_with_progress(path, options, |_, _| {}, |_, _| {}, None, None)
    }
}

impl PdfiumPrinter {
    /// Send prepared pages using the selected driver's native GDI interface.
    pub fn print_with_progress(
        &self, path: &Path, options: PrintTicket, mut progress: impl FnMut(u32,u32),
        mut observed: impl FnMut(u32,std::time::Instant), output: Option<&Path>, source: Option<&[u8]>,
    ) -> Result<(), PdfiumPrinterError> {
        let _com = crate::utils::com::ComInitializer::new();
        unsafe {
            let dev_mode = options'''),
('            let doc_info = DOCINFOW {','''            let output_name = output.map(|p| wchar::to_wide_chars(p.as_os_str()));
            let doc_info = DOCINFOW {'''),
('                lpszOutput: PCWSTR::null(),','                lpszOutput: output_name.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),'),
('''            let start_doc_ret = StartDocW(hdc_print, &doc_info);''','''            let _pdfium_guard = PdfiumGuard::guard();
            // Borrow the caller's immutable PDF bytes until FPDF_CloseDocument.
            let mut file = if source.is_none() { Some(File::open(path).map_err(PdfiumPrinterError::FileIOError)?) } else { None };
            let mut file_delegation = file.as_mut().map(PdfiumCustomDocument::new).transpose().map_err(PdfiumPrinterError::FileIOError)?;
            let document = match source {
                Some(bytes) => FPDF_LoadMemDocument64(bytes.as_ptr().cast(), bytes.len(), ptr::null()),
                None => FPDF_LoadCustomDocument(file_delegation.as_mut().expect("file source").as_mut(), ptr::null()),
            };
            if document.is_null() { return Err(PdfiumPrinterError::PdfiumLoadFailed(FPDF_GetLastError())); }
            defer! { FPDF_CloseDocument(document); }
            let page_count = FPDF_GetPageCount(document);
            if page_count <= 0 { return Err(PdfiumPrinterError::PdfiumLoadFailed(FPDF_GetLastError())); }
            let start_doc_ret = StartDocW(hdc_print, &doc_info);'''),
('''            let _pdfium_guard = PdfiumGuard::guard();
            let mut file = File::open(path).map_err(PdfiumPrinterError::FileIOError)?;
            let mut file_delegation =
                PdfiumCustomDocument::new(&mut file).map_err(PdfiumPrinterError::FileIOError)?;
            let document = FPDF_LoadCustomDocument(file_delegation.as_mut(), ptr::null());
            if document.is_null() {
                return Err(PdfiumPrinterError::PdfiumLoadFailed(FPDF_GetLastError()));
            }
            defer! {
                FPDF_CloseDocument(document);
            }''','''            observed(start_doc_ret as u32, std::time::Instant::now());
            progress(0, page_count as u32);'''),
('            let page_count = FPDF_GetPageCount(document);\n            for page_index','            for page_index'),
('                let page = FPDF_LoadPage(document, page_index);','''                let page = FPDF_LoadPage(document, page_index);
                if page.is_null() { return Err(PdfiumPrinterError::PdfiumLoadFailed(FPDF_GetLastError())); }'''),
('''                let scale = f64::min(
                    paper_width as f64 / page_width as f64,
                    paper_height as f64 / page_height as f64,
                );''','''                // The calling layer already imposed the exact paper and validated
                // driver scaling. Keep the physical page scale; only center the
                // tiny geometric differences between PDF points and device pixels.
                let scale = 1.0_f64;'''),
('''                let end_page_ret = EndPage(hdc_print);
                page_result?;''','''                page_result?;
                let end_page_ret = EndPage(hdc_print);'''),
('''                    return Err(PdfiumPrinterError::EndPageFailed(page_index, end_page_ret));
                }
            }''','''                    return Err(PdfiumPrinterError::EndPageFailed(page_index, end_page_ret));
                }
                progress((page_index + 1) as u32, page_count as u32);
            }'''))
patch(native,('use winprint::printer::{PrinterDevice, WinPdfPrinter};','use winprint::printer::{PrinterDevice, WinPdfPrinter, PdfiumPrinter};'),
('        let memory = jobs == 1 && data.len() <= 64 << 20 && std::env::var_os("PDFCRAFT_FILE_STREAM").is_none();','''        let direct = konica_direct(device.name());
        let budget_mb = std::env::var("PDFCRAFT_TURBO_WORK_MB").ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(6144).clamp(256, 10240);
        let memory_limit = (budget_mb.saturating_mul(1 << 20) / 4).min(1024 << 20);
        let memory = (direct || jobs == 1) && data.len() <= memory_limit && std::env::var_os("PDFCRAFT_FILE_STREAM").is_none();
        eprintln!("V40 print input: {} bytes, direct={}, RAM={}", data.len(), direct, memory);'''),
('        let printer = WinPdfPrinter::new(device);','''        let direct_printer = direct.then(|| PdfiumPrinter::new(device.clone()));
        let printer = WinPdfPrinter::new(device);'''),
('''            printer
                .print_with_sheets''','''            if let Some(gdi) = &direct_printer {
                // No XPS conversion, no full-page bitmap pipeline, no automatic retries.
                if replacement.is_some() { return Err(spool_error("GDI requires the original prepared sheets")); }
                gdi.print_with_progress(&path, ticket.clone(), |processed,total| {
                    drop(provider.take());
                    let (processed,total) = (processed as usize,total as usize);
                    let _ = sender.send((copy * total + processed, jobs * total));
                }, |id,when| { let _ = stamp.set((id,when)); }, None, memory.then_some(data))
                .map_err(|e| spool_error(format!("Turbo GDI: {e}; confira a fila antes de reenviar")))?;
                continue;
            }
            printer
                .print_with_sheets'''))
with native.open("a",encoding="utf-8") as f:f.write("""
pub fn konica_direct(name: &str) -> bool {
    // Known models only. Unknown queues retain the compatibility path.
    if std::env::var("PDFCRAFT_GDI_DISABLE").as_deref() == Ok("1") { return false; }
    let lower = name.to_ascii_lowercase();
    let compact: String = lower.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    (lower.contains("558e") && !lower.contains("c558e"))
        || compact.contains("wfc5710") || compact.contains("wfc5890")
        || std::env::var("PDFCRAFT_GDI_PRINTER").ok().as_deref() == Some(name)
}

pub fn quality_gdi_probe(input: &std::path::Path, output: &std::path::Path) -> Result<(), Error> {
    let dev = named_device("Microsoft Print to PDF").ok_or_else(|| spool_error("virtual printer unavailable"))?;
    let start = std::time::Instant::now();
    let mut sent = 0;
    let mut expected = 0;
    let bytes = std::fs::read(input).map_err(spool_error)?;
    let memory_only = input.with_file_name("V40-memory-only.pdf");
    PdfiumPrinter::new(dev).print_with_progress(&memory_only, PrintTicket::default(), |pages,total| {
        sent = pages;
        expected = total;
        if pages <= 1 || pages == total { eprintln!("V39 GDI {pages}/{total} elapsed {:?}", start.elapsed()); }
    }, |id,_| eprintln!("V39 native job {id}"), Some(output), Some(&bytes)).map_err(spool_error)?;
    if sent == 0 || sent != expected { return Err(spool_error("wrong page count")); }
    Ok(())
}
""")
with lib.open("a",encoding="utf-8") as f:f.write('\n#[cfg(windows)]\npub use windows::{konica_direct, quality_gdi_probe};\n')
