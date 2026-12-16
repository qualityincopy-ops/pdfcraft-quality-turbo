"""V39: use PDFium's GDI/EMF printer for compatible Konica queues.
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
patch(wp,('        unsafe {\n            let dev_mode = options','''        self.print_with_progress(path, options, |_, _| {}, |_, _| {}, None)
    }
}

impl PdfiumPrinter {
    /// Send prepared pages using the selected driver's native GDI interface.
    pub fn print_with_progress(
        &self, path: &Path, options: PrintTicket, mut progress: impl FnMut(u32,u32),
        mut observed: impl FnMut(u32,std::time::Instant), output: Option<&Path>,
    ) -> Result<(), PdfiumPrinterError> {
        let _com = crate::utils::com::ComInitializer::new();
        unsafe {
            let dev_mode = options'''),
('            let doc_info = DOCINFOW {','''            let output_name = output.map(|p| wchar::to_wide_chars(p.as_os_str()));
            let doc_info = DOCINFOW {'''),
('                lpszOutput: PCWSTR::null(),','                lpszOutput: output_name.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),'),
('''            let start_doc_ret = StartDocW(hdc_print, &doc_info);''','''            let _pdfium_guard = PdfiumGuard::guard();
            let mut file = File::open(path).map_err(PdfiumPrinterError::FileIOError)?;
            let mut file_delegation = PdfiumCustomDocument::new(&mut file).map_err(PdfiumPrinterError::FileIOError)?;
            let document = FPDF_LoadCustomDocument(file_delegation.as_mut(), ptr::null());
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
('        let memory = jobs == 1 && data.len()','        let direct = konica_direct(device.name());\n        let memory = !direct && jobs == 1 && data.len()'),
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
                }, |id,when| { let _ = stamp.set((id,when)); }, None)
                .map_err(|e| spool_error(format!("Konica GDI: {e}; confira a fila antes de reenviar")))?;
                continue;
            }
            printer
                .print_with_sheets'''))
with native.open("a",encoding="utf-8") as f:f.write("""
pub fn konica_direct(name: &str) -> bool {
    // Queue labels normally include the vendor/model. Renamed queues can opt in
    // with an explicit per-queue label, without changing any other printer.
    let lower = name.to_ascii_lowercase();
    lower.contains("558e") && !lower.contains("c558e")
        || std::env::var("PDFCRAFT_GDI_PRINTER").ok().as_deref() == Some(name)
}

pub fn quality_gdi_probe(input: &std::path::Path, output: &std::path::Path) -> Result<(), Error> {
    let dev = named_device("Microsoft Print to PDF").ok_or_else(|| spool_error("virtual printer unavailable"))?;
    let start = std::time::Instant::now();
    let mut sent = 0;
    let mut expected = 0;
    PdfiumPrinter::new(dev).print_with_progress(input, PrintTicket::default(), |pages,total| {
        sent = pages;
        expected = total;
        if pages <= 1 || pages == total { eprintln!("V39 GDI {pages}/{total} elapsed {:?}", start.elapsed()); }
    }, |id,_| eprintln!("V39 native job {id}"), Some(output)).map_err(spool_error)?;
    if sent == 0 || sent != expected { return Err(spool_error("wrong page count")); }
    Ok(())
}
""")
with lib.open("a",encoding="utf-8") as f:f.write('\n#[cfg(windows)]\npub use windows::{konica_direct, quality_gdi_probe};\n')
