"""Extend the two pinned Windows adapters in the disposable Actions checkout."""
from pathlib import Path
import os

root = Path(os.environ.get("CARGO_HOME", str(Path.home()/".cargo")))/"git"/"checkouts"

def find(pattern):
    found = list(root.glob(pattern))
    if len(found) != 1:
        raise RuntimeError(f"Expected one pinned source for {pattern}: {found}")
    return found[0]

def replace(source, old, new):
    if source.count(old) != 1:
        raise RuntimeError(f"Unexpected print dependency revision at {old[:64]}")
    return source.replace(old, new)

wp = find("winprint*-*/8ae097e*/src/printer/win_pdf.rs")
native = find("craft-libs-*/6afe03f*/crates/print/src/windows.rs")
lib = native.with_name("lib.rs")
w = wp.read_text(encoding="utf8")
c = native.read_text(encoding="utf8")
l = lib.read_text(encoding="utf8")
marker = "        let context = DxgiPrintContext::new("
w = replace(w, marker, '''        self.print_with_sheets(path, options, progress, |_, _| Ok(None))
    }

    /// Print with optional one-page replacements in the same Direct2D job.
    pub fn print_with_sheets(
        &self,
        path: &Path,
        options: PrintTicket,
        mut progress: impl FnMut(u32, u32),
        mut replacement: impl FnMut(u32, u32) -> std::io::Result<Option<std::path::PathBuf>>,
    ) -> Result<(), WinPdfPrinterError> {
''' + marker)
w = w.replace("mut progress: impl FnMut", "progress: impl FnMut", 1)
w = replace(w, "                let pdf_page = pdf_document\n                    .GetPage(i)", '''                let replacement_path = replacement(i, page_count)
                    .map_err(WinPdfPrinterError::InvalidPath)?;
                let replacement_doc = replacement_path.as_deref().map(load_document).transpose()?;
                let (source_doc, index) = match &replacement_doc {
                    Some(single) => {
                        if single.PageCount().map_err(WinPdfPrinterError::RenderError)? != 1 {
                            return Err(WinPdfPrinterError::InvalidPath(std::io::Error::other("Invalid replacement page")));
                        }
                        (single, 0)
                    }
                    None => (&pdf_document, i),
                };
                let pdf_page = source_doc
                    .GetPage(index)''')
w = replace(w, "                progress(i + 1, page_count);", '''                drop(pdf_page);
                drop(replacement_doc);
                if let Some(tmp) = replacement_path {
                    let _ = std::fs::remove_file(tmp);
                }
                progress(i + 1, page_count);''')

marker = "    let read = sheets::read(pdf)?;"
c = replace(c, marker, '''    submit_sheets(pdf, job, progress, cancel, None)
}

pub(crate) fn submit_sheets(
    pdf: &[u8], job: &Job, progress: &mut dyn FnMut(usize, usize), cancel: &Cancel,
    mut replacement: Option<&mut crate::SheetSource<'_>>,
) -> Result<String, Error> {
''' + marker)
c = replace(c, "        let mut first = Some(print_ticket_provider());", '''        if replacement.is_some() && (jobs != 1 || updated.is_some() || repeat.is_some() || job.copies != 1) {
            return Err(spool_error("A composição das folhas mudou antes da impressão."));
        }
        let mut first = Some(print_ticket_provider());''')
c = replace(c, ".print_with_progress(&path, ticket.clone(),", ".print_with_sheets(&path, ticket.clone(),")
marker = "                    let _ = sender.send((copy * total + processed, jobs * total));"
c = replace(c, marker, marker + '''
                }, |index, total| {
                    let Some(next) = replacement.as_deref_mut() else { return Ok(None) };
                    let Some(data) = next(index as usize, total as usize)? else { return Ok(None) };
                    let target = path.with_file_name(format!("sheet-{index}.pdf"));
                    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&target)?;
                    file.write_all(&data)?;
                    drop(file);
                    Ok(Some(target))''')
l += '''
#[cfg(windows)]
pub type SheetSource<'a> = dyn FnMut(usize, usize) -> std::io::Result<Option<Vec<u8>>> + Send + 'a;

#[cfg(windows)]
pub fn submit_sheets(
    pdf: &[u8], job: &Job, progress: &mut dyn FnMut(usize, usize), source: &mut SheetSource<'_>,
) -> Result<String, Error> {
    windows::submit_sheets(pdf, job, progress, &Cancel::new(), Some(source))
}
'''
for path, body in [(wp,w),(native,c),(lib,l)]:
    path.write_text(body, encoding="utf8")
