//! System print spooler supplied by craft-print. PDF composition and permission checks
//! stay in PdfCraft; these adapters retain the application's print-error surface.

pub use craft_print::{
    AUTO_SELECT, DriverSettings, Duplex, HANDLED_OPTIONS, HAS_PRINTER_PREFERENCES, Job, Printer, PrinterOption, Scaling, apply_queue_defaults, lp_args,
    lpstat_command, parse_lpoptions, parse_lpstat, parse_lpstat_e, parse_ppd, parse_windows_printers, ppd_text, printers_parsed,
};

pub use craft_print::rgb;

#[cfg(any(windows, test))]
mod windows_duplex;

#[cfg(windows)]
mod native_558e;

#[cfg(windows)]
mod raw_558e;

/// V48 uses RAW automatically for the verified monochrome Konica. Opting out is explicit.
#[cfg(windows)]
pub fn quality_v48_raw_enabled() -> bool {
    std::env::var("PDFCRAFT_RAW_558E").as_deref() != Ok("0")
}

/// Does the source already represent the requested sheets? False means compose a single
/// print-ready PDF, NOT switching from RAW to GDI. Works for any matching paper size.
pub fn quality_v48_raw_document(pages: &[usize], sizes: &[(f64,f64)], paper: (f64,f64), orientation: &str) -> bool {
    let matches_paper = |(w,h): (f64,f64)| {
        w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0
            && (w.min(h)-paper.0.min(paper.1)).abs() <= 3.0
            && (w.max(h)-paper.0.max(paper.1)).abs() <= 3.0
    };
    !sizes.is_empty() && orientation == "auto"
        && pages.iter().copied().eq(0..sizes.len()) && sizes.iter().copied().all(matches_paper)
}

/// Generate copy order in one PDF, keeping duplex pairs intact and inserting a blank
/// back between odd-length copies. A blank is represented by None.
#[cfg(any(windows,test))]
fn raw_copy_order(count: usize, copies: u32, collate: bool, duplex: bool) -> Option<Vec<Option<usize>>> {
    let copies = usize::try_from(copies).ok()?;
    let stride = count.checked_add(usize::from(duplex && count % 2 != 0))?;
    let total = stride.checked_mul(copies)?;
    if count == 0 || total == 0 || total > 1_000_000 { return None; }
    let mut order = Vec::with_capacity(total);
    if collate {
        for _ in 0..copies {
            order.extend((0..stride).map(|p| (p < count).then_some(p)));
        }
    } else {
        let step = if duplex { 2 } else { 1 };
        for start in (0..stride).step_by(step) {
            for _ in 0..copies {
                order.extend((start..start+step).map(|p| (p < count).then_some(p)));
            }
        }
    }
    // The last copy's blank reverse needs no page: the device ejects the last sheet.
    if order.last() == Some(&None) { order.pop(); }
    Some(order)
}

/// Reuse content streams and resources instead of drawing one image per copy.
#[cfg(any(windows,test))]
fn raw_repeat_sheets(pdf: &[u8], copies: u32, collate: bool, duplex: bool) -> Result<(Vec<u8>,usize), crate::PrintError> {
    use pdfcraft_cos::{Dict,Document,Object,SaveOptions,write_full};
    let err = |reason: &str| crate::PrintError::Spool(reason.to_string());
    let mut doc = Document::open(std::sync::Arc::new(pdf.to_vec())).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    let pages = pdfcraft_model::pages(&doc);
    let order = raw_copy_order(pages.len(),copies,collate,duplex).ok_or_else(|| err("Quantidade de folhas RAW inválida"))?;
    let mut root = doc.trailer().get(b"Root").and_then(|r| doc.resolve(r).as_dict().cloned()).ok_or_else(|| err("PDF RAW sem catálogo"))?;
    let tree = doc.add(Object::Null);
    let mut kids = Vec::with_capacity(order.len());
    let mut last = (595.28,841.89);
    for index in order {
        let mut page = if let Some(index) = index {
            last = pages[index].display_size(&doc);
            pages[index].dict.clone()
        } else {
            let mut blank = Dict::new();
            blank.set(b"Type".to_vec(),Object::name("Page"));
            blank.set(b"MediaBox".to_vec(),Object::Array([0.0,0.0,last.0,last.1].iter().map(|v|Object::Real(*v)).collect()));
            blank.set(b"Resources".to_vec(),Object::Dict(Dict::new()));
            blank
        };
        page.set(b"Parent".to_vec(),Object::Ref(tree));
        kids.push(Object::Ref(doc.add(Object::Dict(page))));
    }
    let count = kids.len();
    let mut node = Dict::new();
    node.set(b"Type".to_vec(),Object::name("Pages"));
    node.set(b"Count".to_vec(),Object::Int(count as i64));
    node.set(b"Kids".to_vec(),Object::Array(kids));
    doc.set(tree,Object::Dict(node));
    root.set(b"Pages".to_vec(),Object::Ref(tree));
    let catalog = doc.add(Object::Dict(root));
    doc.trailer_mut().set(b"Root".to_vec(),Object::Ref(catalog));
    let output = write_full(&doc,&SaveOptions::default()).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    Ok((output,count))
}

#[cfg(windows)]
pub fn submit_raw_original_558e(pdf: &[u8], job: &Job, pages: usize, progress: &mut dyn FnMut(usize,usize)) -> Result<String, crate::PrintError> {
    if job.copies > 1 {
        let duplex = matches!(job.duplex,Some(Duplex::LongEdge | Duplex::ShortEdge));
        let (repeated,count) = raw_repeat_sheets(pdf,job.copies,job.collate,duplex)?;
        let mut single = job.clone();
        single.copies = 1;
        return raw_558e::submit(&repeated,&single,count,progress);
    }
    let count = if pages > 0 { pages } else {
        let doc = pdfcraft_cos::Document::open(std::sync::Arc::new(pdf.to_vec())).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
        pdfcraft_model::pages(&doc).len()
    };
    raw_558e::submit(pdf,job,count,progress)
}

#[cfg(test)]
#[test]
fn quality_v48_raw_original_any_matching_size_and_copy_order() {
    for paper in [(595.28,841.89),(841.89,1190.55),(612.0,792.0),(360.0,504.0)] {
        let sizes = vec![paper;200];
        let pages: Vec<_> = (0..200).collect();
        assert!(quality_v48_raw_document(&pages,&sizes,paper,"auto"));
        assert!(!quality_v48_raw_document(&pages[1..14],&sizes,paper,"auto"));
        assert!(!quality_v48_raw_document(&pages,&sizes,paper,"portrait"));
    }
    let p=Some;
    assert_eq!(raw_copy_order(3,2,true,false),Some(vec![p(0),p(1),p(2),p(0),p(1),p(2)]));
    assert_eq!(raw_copy_order(3,2,false,false),Some(vec![p(0),p(0),p(1),p(1),p(2),p(2)]));
    assert_eq!(raw_copy_order(3,2,true,true),Some(vec![p(0),p(1),p(2),None,p(0),p(1),p(2)]));
    assert_eq!(raw_copy_order(3,2,false,true),Some(vec![p(0),p(1),p(0),p(1),p(2),None,p(2)]));
    assert!(raw_copy_order(1_000_000,2,true,false).is_none());
}

#[cfg(test)]
#[test]
fn quality_v48_raw_composed_13_selected_landscape_and_duplex_copies() {
    use pdfcraft_cos::Document;
    use std::sync::Arc;
    let count=20usize;
    let kids=(0..count).map(|i|format!("{} 0 R",3+i*2)).collect::<Vec<_>>().join(" ");
    let mut objects=vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>")];
    for i in 0..count {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> /Contents {} 0 R >>",4+i*2));
        let marks=format!("0 g {} 100 60 80 re f",40+i*10);
        objects.push(format!("<< /Length {} >>\nstream\n{marks}\nendstream",marks.len()));
    }
    let mut bytes=b"%PDF-1.4\n".to_vec();
    let mut offsets=vec![0];
    for (i,object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n",i+1).as_bytes());
    }
    let xref=bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n",offsets.len()).as_bytes());
    for offset in offsets.iter().skip(1) {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",offsets.len()).as_bytes());
    let source=Document::open(Arc::new(bytes)).expect("fixture");
    let settings=crate::Settings {
        pages:(2..15).collect(),paper:(595.28,841.89),
        orientation:crate::Orientation::Landscape,
        layout:crate::Layout::Size(crate::SizeMode::Fit),
        content:crate::Content::DocumentAndMarkups,crops:Vec::new(),raster:None,area:None,
    };
    let composed=crate::impose(&source,&settings).expect("print-ready selected vector pages");
    let ready=Document::open(Arc::new(composed.clone())).expect("composed");
    let pages=pdfcraft_model::pages(&ready);
    assert_eq!(pages.len(),13);
    assert!(pages.iter().all(|p|{let(w,h)=p.display_size(&ready);w>h}));
    let (copies,n)=raw_repeat_sheets(&composed,2,true,true).expect("repeat the 13 sheets, no render");
    assert_eq!(n,27);
    let repeated=Document::open(Arc::new(copies)).expect("repeated");
    let pages=pdfcraft_model::pages(&repeated);
    assert_eq!(pages.len(),27);
    assert!(!pages[13].dict.contains(b"Contents"));
    assert!(pages[14].dict.contains(b"Contents"));
}

/// Use the physically verified route for the shop's monochrome 558e only.
#[cfg(windows)]
pub fn native_558e_name(queue: &str) -> bool {
    queue.to_ascii_lowercase().contains("558e")
}

/// Native BAT route: selected source pages of the unchanged PDF, without any composition.
#[cfg(windows)]
pub fn submit_native_original(pdf: &[u8], job: &Job, pages: &[usize], paper: (f64,f64), orientation: &str, progress: &mut dyn FnMut(usize, usize)) -> Result<String, crate::PrintError> {
    if !job.printer.as_deref().is_some_and(native_558e_name) || pages.is_empty() {
        return Err(crate::PrintError::Spool("Selecao de impressao nativa invalida".into()));
    }
    native_558e::submit(pdf, job, Some(pages), Some(paper), orientation, progress)
}

/// Windows: the in-box DLLs printing draws and describes jobs with. The executables delay-load
/// them (`apps/pdfcraft{,-cli}/build.rs`, and `build.rs` for this crate's tests: the same list)
/// so a Windows installation without them still starts (#2630); a call into a missing
/// delay-loaded DLL would end the process, so printing checks for them first.
#[cfg(windows)]
pub(crate) const PRINT_DLLS: [&str; 2] = ["windows.data.pdf.dll", "prntvpt.dll"];

/// The first print DLL missing from `system32`, if any.
#[cfg(windows)]
pub(crate) fn missing_print_dll_in(system32: &std::path::Path) -> Option<&'static str> {
    PRINT_DLLS.into_iter().find(|dll| !system32.join(dll).is_file())
}

#[cfg(all(windows, test))]
thread_local! {
    /// Tests: the folder the print DLLs are looked for in, instead of the system's, so the
    /// public entry points can be checked against a Windows that lacks them.
    pub(crate) static SYSTEM32_FOR_TEST: std::cell::RefCell<Option<std::path::PathBuf>> = const { std::cell::RefCell::new(None) };
    /// Tests: how many times [`printers`], [`printer_queues`] or [`two_sided`] asked the system's
    /// printer backend, so a test can tell the guard answered without relying on the machine
    /// having no printers.
    pub(crate) static PRINTER_BACKEND_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The first print DLL this Windows installation lacks. `None` when all are there, and when the
/// system folder is unknown (the loader then decides, as before).
fn missing_print_dll() -> Option<&'static str> {
    #[cfg(windows)]
    {
        #[cfg(test)]
        if let Some(dir) = SYSTEM32_FOR_TEST.with(|d| d.borrow().clone()) {
            return missing_print_dll_in(&dir);
        }
        let root = std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"))?;
        missing_print_dll_in(&std::path::Path::new(&root).join("System32"))
    }
    #[cfg(not(windows))]
    None
}

fn unavailable(dll: &str) -> crate::PrintError {
    crate::PrintError::Spool(format!("printing needs {dll}, which this Windows installation lacks; use Save as PDF instead"))
}

/// Keeps two threads of this process out of the Windows PrintTicket provider (`PTOpenProvider`
/// and the calls on its handle) at the same time. When two threads make the process's first calls
/// together, winspool can keep a pointer to a device capabilities cache it has freed, and a later
/// call crashes the process. All entry points in this process that query driver capabilities
/// or submit jobs share this process-wide lock.
#[cfg(windows)]
static PRINT_TICKET_PROVIDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
pub(crate) fn print_ticket_provider() -> std::sync::MutexGuard<'static, ()> {
    PRINT_TICKET_PROVIDER.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The system's printers; none on a Windows installation without the print DLLs.
pub fn printers() -> Vec<Printer> {
    if missing_print_dll().is_some() {
        return Vec::new();
    }
    #[cfg(all(windows, test))]
    PRINTER_BACKEND_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    #[cfg(windows)]
    let _provider = print_ticket_provider();
    craft_print::printers()
}

/// The system's print queues without asking any driver, so a Print dialog's list never waits on
/// a printer (#2192); none on a Windows installation without the print DLLs, as [`printers`].
pub fn printer_queues() -> Vec<Printer> {
    if missing_print_dll().is_some() {
        return Vec::new();
    }
    #[cfg(all(windows, test))]
    PRINTER_BACKEND_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    craft_print::printer_queues()
}

/// Whether `printer`'s driver renders XPS itself (Windows: v4 drivers, and v3 drivers with an XPS
/// rendering filter); `Some(false)` for a GDI driver, `None` when it can't be read, on a Windows
/// installation without the print DLLs, and on other systems. See [`gdi_driver`].
pub fn xps_driver(printer: &str) -> Option<bool> {
    if missing_print_dll().is_some() {
        return None;
    }
    #[cfg(windows)]
    let _provider = print_ticket_provider();
    craft_print::xps_driver(printer)
}

/// Whether `printer`'s driver is a GDI (v3) one, which the XPS print API reaches through Windows'
/// XPS-to-GDI conversion: a page with transparency prints there with halos, as black boxes or not
/// at all (#5838, #5940, #6155), so the copy for it has its transparent sheets flattened first
/// (`pdfcraft_engine::spooler::spooler_copy`). False when that can't be told.
pub fn gdi_driver(printer: &str) -> bool {
    xps_driver(printer) == Some(false)
}

/// Whether `printer`'s driver takes two-sided settings, read for that one printer; it can wait
/// on the device, so call it off the UI thread. Unknown on a Windows installation without the
/// print DLLs: reading it goes through them.
pub fn two_sided(printer: &str) -> Option<bool> {
    if missing_print_dll().is_some() {
        return None;
    }
    #[cfg(all(windows, test))]
    PRINTER_BACKEND_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    #[cfg(windows)]
    let _provider = print_ticket_provider();
    craft_print::two_sided(printer)
}

/// The driver's job options for a printer (CUPS: its PPD, with the queue's current defaults);
/// empty when it has none or on other platforms. Reads files and runs `lpoptions`, so call it
/// when the user asks, not every frame.
pub fn printer_options(printer: &str) -> Vec<PrinterOption> {
    printer_options_in(printer, "en")
}

/// [`printer_options`] with the driver's own names in `lang` (a UI language code such as `bg`,
/// `pt-br` or `zh-hans`) where its PPD has them (`*bg.Translation`, `*bg.InputSlot Tray2/…`);
/// the driver's default names otherwise.
pub fn printer_options_in(printer: &str, lang: &str) -> Vec<PrinterOption> {
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        printer_options_via_within(printer, std::path::Path::new("/etc/cups/ppd"), std::process::Command::new("lpoptions"), LPOPTIONS_LIMIT, lang)
    }
    #[cfg(not(all(unix, not(target_arch = "wasm32"))))]
    {
        let _ = lang;
        #[cfg(windows)]
        { if missing_print_dll().is_some() { return Vec::new(); } let _guard = print_ticket_provider(); craft_print::quality_quick_options(printer, None) }
        #[cfg(not(windows))]
        { craft_print::printer_options(printer) }
    }
}

/// How long `lpoptions` may take: a CUPS that has stopped answering must not hold whoever asked
/// (#1818). After this the PPD's own defaults stand.
#[cfg(all(unix, not(target_arch = "wasm32")))]
const LPOPTIONS_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The most of a command's output that is kept (`lpoptions -l` is a few kilobytes).
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
const OUTPUT_CAP: u64 = 4 << 20;

/// Run `command` and collect its standard output, giving it `limit`: a command still running
/// then is killed and reaped, and the error is `TimedOut`. Standard input and error are not
/// connected. The exit status is not checked, as `Command::output` leaves it to the caller.
/// Only CUPS runs a command today; the tests cover every desktop platform.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn output_within(command: &mut std::process::Command, limit: std::time::Duration) -> std::io::Result<Vec<u8>> {
    use std::io::Read as _;
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let stop = |child: &mut std::process::Child| {
        let _ = child.kill();
        let _ = child.wait();
    };
    let Some(mut stdout) = child.stdout.take() else {
        stop(&mut child);
        return Err(std::io::Error::other("the command's output could not be read"));
    };
    // Read on a thread of its own, so a full pipe never holds the command while the deadline is
    // kept here. Past the cap the rest is drained and dropped, so the command still finishes.
    // The output comes back over a channel rather than through `join`: a process the command
    // started can keep the pipe open after the command itself has exited or been killed, and
    // the wait for the output must end at the deadline too. Such a reader is left to finish on
    // its own when that process closes the pipe.
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new().name("command output".into()).spawn(move || {
        let mut out = Vec::new();
        let read = (&mut stdout).take(OUTPUT_CAP).read_to_end(&mut out);
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        let _ = tx.send(read.map(|_| out));
    });
    if let Err(e) = reader {
        stop(&mut child);
        return Err(e);
    }
    let timed_out = || std::io::Error::new(std::io::ErrorKind::TimedOut, format!("the command did not answer within {limit:?}"));
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                // A moment's grace, so output written just before an exit at the deadline counts.
                let left = deadline.saturating_duration_since(std::time::Instant::now()).max(std::time::Duration::from_millis(100));
                return match rx.recv_timeout(left) {
                    Ok(read) => read,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(timed_out()),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(std::io::Error::other("the command's output was lost")),
                };
            }
            Ok(None) if std::time::Instant::now() >= deadline => {
                stop(&mut child);
                return Err(timed_out());
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(e) => {
                stop(&mut child);
                return Err(e);
            }
        }
    }
}

/// The queue of a CUPS destination (`queue` or `queue/instance`); `None` when either part is not
/// a plain name. Neither part is a path: dot components, backslashes and any further separator
/// are refused before I/O. A leading `-` is refused too: `lpoptions` parses its argv with getopt,
/// so `-p -E -l` would read `-E` as an option rather than as the destination, and `--` cannot
/// help because it ends option parsing before the `-p` that names the queue.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn queue_of(printer: &str) -> Option<&str> {
    let (queue, instance) = printer.split_once('/').map_or((printer, None), |(q, i)| (q, Some(i)));
    let valid = |name: &str| {
        !name.is_empty()
            && name.len() <= 64
            && !name.starts_with('-')
            && !matches!(name, "." | "..")
            && name.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b'\\' | b':' | b'=' | b'"'))
    };
    (valid(queue) && instance.is_none_or(valid)).then_some(queue)
}

/// The queue's PPD in `ppd_dir`, at most 16 MiB of it; `None` when the queue has none.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn read_ppd(ppd_dir: &std::path::Path, queue: &str) -> Option<Vec<u8>> {
    use std::io::Read as _;
    const PPD_CAP: u64 = 16 << 20;
    let file = std::fs::File::open(ppd_dir.join(format!("{queue}.ppd"))).ok()?;
    let mut bytes = Vec::new();
    file.take(PPD_CAP).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Read a destination's options with the PPD directory and command supplied, so tests need
/// neither a system queue nor a physical printer. CUPS instances share their queue's PPD but
/// have their own defaults, queried with the complete `queue/instance` destination. `limit` is
/// how long the command may take before the PPD's defaults stand on their own.
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub(crate) fn printer_options_via_within(
    printer: &str,
    ppd_dir: &std::path::Path,
    mut lpoptions: std::process::Command,
    limit: std::time::Duration,
    lang: &str,
) -> Vec<PrinterOption> {
    let Some(queue) = queue_of(printer) else { return Vec::new() };
    let ppd = read_ppd(ppd_dir, queue);
    let mut options = ppd.as_deref().map(|b| parse_ppd(&ppd_text(b))).unwrap_or_default();
    let lpoptions_out = output_within(lpoptions.args(["-p", printer, "-l"]), limit).ok();
    let current = lpoptions_out.as_deref().map(|out| parse_lpoptions(&String::from_utf8_lossy(out))).unwrap_or_default();
    if options.is_empty() {
        // The PPD is missing or unreadable (#4699). The same `lpoptions -l` listing carries every
        // option with its choices and default; build a fallback list from it.
        if let Some(out) = &lpoptions_out {
            options = parse_lpoptions_list(&String::from_utf8_lossy(out));
        }
    }
    // After the fallback: a readable PPD whose `*OpenUI` blocks yielded nothing still supplies the
    // translations, and `localize` leaves options it cannot translate untouched.
    if let Some(b) = &ppd {
        localize(&mut options, b, lang);
    }
    // The queue's current choices become the defaults (names matched as CUPS matches them). On
    // macOS the paper tray also starts on Auto Select, which is what a job naming no tray asks
    // for, so the printer isn't held on an empty default tray (#3752, storytold/craft-libs#232).
    apply_queue_defaults(&mut options, &current);
    options
}

/// Caps that match [`craft_print::parse_ppd`]: a malformed spooler answer is not allowed to
/// dominate memory or the dialog.
#[cfg(all(unix, not(target_arch = "wasm32")))]
const MAX_LPOPTIONS_OPTIONS: usize = 400;
#[cfg(all(unix, not(target_arch = "wasm32")))]
const MAX_LPOPTIONS_CHOICES: usize = 400;
#[cfg(all(unix, not(target_arch = "wasm32")))]
const MAX_LPOPTIONS_LABEL: usize = 256;

/// A PPD keyword: printable ASCII without spaces, `/`, `:`, `=` or `"`.
#[cfg(all(unix, not(target_arch = "wasm32")))]
// The three name helpers below mirror `is_ppd_keyword`, `name_label` and `ppd_label` in craft-print,
// which are private there: keep them in step with that crate, or they will accept in one reader what
// the other refuses.
fn is_lpoptions_keyword(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b':' | b'=' | b'"'))
}

/// `Name/Label` → (`Name`, `Label`), the label falling back to the name.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn lpoptions_name_label(s: &str) -> (&str, &str) {
    match s.split_once('/') {
        Some((n, l)) if !l.trim().is_empty() => (n.trim(), l.trim()),
        Some((n, _)) => (n.trim(), n.trim()),
        None => (s.trim(), s.trim()),
    }
}

/// `label`, cut to [`MAX_LPOPTIONS_LABEL`] characters.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn lpoptions_label(label: &str) -> String {
    label.chars().take(MAX_LPOPTIONS_LABEL).collect()
}

/// Whether `choice` is a custom-value template. For a choice the user has to type, `lpoptions -l`
/// prints `Custom`, `Custom.<TYPE>` (`Custom.PASSCODE`, `Custom.STRING`, …) or `Custom.WIDTHxHEIGHT`
/// in place of the choices, and the value is not something Craft can collect: it would be sent to
/// the driver as the literal text. The prefix is reserved by CUPS, case-insensitively.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn is_lpoptions_custom_template(choice: &str) -> bool {
    match choice.split_once('.') {
        Some((name, _)) => name.eq_ignore_ascii_case("Custom"),
        None => choice.eq_ignore_ascii_case("Custom"),
    }
}

/// Build [`PrinterOption`]s from the `lpoptions -p NAME -l` listing (`Key/Label: a *b c`). This is
/// the fallback when the PPD cannot be read, so there is no group information: every option lands in
/// one unnamed group, and the listing cannot say which options sit under `InstallableOptions`, so an
/// optional-hardware entry that [`parse_ppd`] drops may appear here. The starred choice is the
/// driver's default. Options Craft handles itself ([`HANDLED_OPTIONS`]) and custom-value templates
/// ([`is_lpoptions_custom_template`]) are skipped.
///
/// The line is split at its **last** colon, not its first: `list_group()` prints the option as
/// `"%s/%s:"` from the PPD's keyword and translated text, then every choice as a bare `" %s"`, so
/// text such as `Supporto: Tipo` carries colons while a choice keyword cannot. Splitting at the
/// first colon would turn the rest of the label into invented choices.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn parse_lpoptions_list(out: &str) -> Vec<PrinterOption> {
    let mut options = Vec::new();
    for line in out.lines() {
        let line = line.trim_end_matches('\r');
        let Some((head, choices)) = line.rsplit_once(':') else {
            continue;
        };
        let (key, label) = lpoptions_name_label(head);
        if !is_lpoptions_keyword(key) || HANDLED_OPTIONS.contains(&key) {
            continue;
        }
        let mut choice_list = Vec::new();
        let mut default = String::new();
        // Set when the choice CUPS marks is a template the dialog cannot collect. The printer keeps
        // that value, so standing in the first retained choice would show a default the job does not
        // use: only options changed away from the default are submitted.
        let mut marked_template = false;
        for token in choices.split_whitespace() {
            let starred = token.starts_with('*');
            let (choice_key, choice_label) = lpoptions_name_label(token.strip_prefix('*').unwrap_or(token));
            if !is_lpoptions_keyword(choice_key) || is_lpoptions_custom_template(choice_key) {
                marked_template |= starred && is_lpoptions_custom_template(choice_key);
                continue;
            }
            if starred {
                default = choice_key.to_string();
            }
            if choice_list.len() < MAX_LPOPTIONS_CHOICES && choice_list.iter().all(|(c, _)| c != choice_key) {
                choice_list.push((choice_key.to_string(), lpoptions_label(choice_label)));
            }
        }
        if choice_list.is_empty() || options.len() >= MAX_LPOPTIONS_OPTIONS {
            continue;
        }
        if default.is_empty() && !marked_template {
            // No choice marked at all: the dialog needs something selected, and the listing has
            // nothing better than the first one to offer.
            default = choice_list.first().map(|(c, _)| c.clone()).unwrap_or_default();
        }
        options.push(PrinterOption { key: key.to_string(), label: lpoptions_label(label), group: String::new(), choices: choice_list, default });
    }
    options
}

/// The keys the macOS print dialog names a job's title and owner under.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const JOB_NAME_KEY: &str = "com.apple.print.JobInfo.PMJobName";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const JOB_OWNER_KEY: &str = "com.apple.print.JobInfo.PMJobOwner";

/// `text` as a job option's value: `lp_args` passes on only printable ASCII, up to 64 bytes,
/// without `/ : = "`, and CUPS would take `'` and `\` as quoting and `{` as the start of a
/// collection, so all of these become `_`. Text with nothing left of it, such as a title in
/// another script, takes `fallback`: the job must still name something. So does a bare `true` or
/// `false`, which CUPS would send as a boolean, not the name a filter reads.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn job_option_value(text: &str, fallback: &str) -> String {
    let kept = |c: char| c.is_ascii_graphic() && !matches!(c, '/' | ':' | '=' | '"' | '\'' | '\\' | '{');
    let value: String = text.chars().take(64).map(|c| if kept(c) { c } else { '_' }).collect();
    if !text.chars().any(kept) || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false") {
        return fallback.to_string();
    }
    value
}

/// `job` naming its title and `owner` as a job from the macOS print dialog does. `lp` sends
/// neither, and a driver's filter can depend on them: Kyocera's crashes without them, so nothing
/// prints, while the same file sent with both does (#5743). A value the caller set stands: the
/// last of a repeated option wins in CUPS, which compares their names without case.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn with_job_info(job: &Job, owner: Option<&str>) -> Job {
    let mut named = job.clone();
    for (key, value) in [(JOB_NAME_KEY, job.title.as_str()), (JOB_OWNER_KEY, owner.unwrap_or_default())] {
        if !job.options.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)) {
            named.options.push((key.to_string(), job_option_value(value, "PdfCraft")));
        }
    }
    named
}

/// The job as the system spooler takes it.
fn spooled(job: &Job) -> Job {
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    let job = &with_ppd_media(job, |printer| ppd_papers_in(printer, std::path::Path::new("/etc/cups/ppd")));
    #[cfg(target_os = "macos")]
    {
        with_job_info(job, std::env::var("USER").ok().as_deref())
    }
    #[cfg(not(target_os = "macos"))]
    {
        job.clone()
    }
}

/// Submit a PDF to the system print spooler for the configured `job`.
pub fn submit(pdf: &[u8], job: &Job) -> Result<String, crate::PrintError> {
    #[cfg(windows)]
    if job.printer.as_deref().is_some_and(native_558e_name) {
        return if quality_v48_raw_enabled() {
            submit_raw_original_558e(pdf,job,0,&mut |_, _| {})
        } else { native_558e::submit(pdf, job, None, None, "auto", &mut |_, _| {}) };
    }
    if let Some(dll) = missing_print_dll() {
        return Err(unavailable(dll));
    }
    #[cfg(windows)]
    let _provider = print_ticket_provider();
    #[cfg(windows)]
    let resolved = windows_duplex::job(job);
    #[cfg(windows)]
    let job = resolved.as_ref();
    let pdf = spooled_pdf(pdf, crate::font_names::RENAME_FOR_SPOOLER);
    craft_print::submit(&pdf, &spooled(job)).map_err(|e| crate::PrintError::Spool(e.to_string()))
}

/// [`submit`], told `(sent, sheets)` as each sheet reaches the spooler (Windows; CUPS takes the
/// whole PDF at once and reports nothing).
pub fn submit_with_progress(pdf: &[u8], job: &Job, progress: &mut dyn FnMut(usize, usize)) -> Result<String, crate::PrintError> {
    submit_prepared_with_progress(pdf, job, false, progress)
}

#[cfg(windows)]
pub use craft_print::{begin_print, memory_pdf_pages, konica_direct, quality_gdi_probe, quality_dib_probe};

/// Keep driver-safe font names in the same cache as prepared image tiles.
#[cfg(windows)]
pub fn protect_fonts(input: std::sync::Arc<Vec<u8>>) -> std::sync::Arc<Vec<u8>> {
    if crate::font_names::RENAME_FOR_SPOOLER {
        if let Ok(Some(output)) = crate::font_names::distinct(&input) {
            return std::sync::Arc::new(output);
        }
    }
    input
}

/// The caller can supply image-only or already font-protected output.
pub fn submit_prepared_with_progress(pdf: &[u8], job: &Job, rasterized: bool, progress: &mut dyn FnMut(usize, usize)) -> Result<String, crate::PrintError> {
    #[cfg(windows)]
    if job.printer.as_deref().is_some_and(native_558e_name) {
        return if quality_v48_raw_enabled() {
            submit_raw_original_558e(pdf,job,0,progress)
        } else { native_558e::submit(pdf, job, None, None, "auto", progress) };
    }
    if let Some(dll) = missing_print_dll() {
        return Err(unavailable(dll));
    }
    let pdf = spooled_pdf(pdf, crate::font_names::RENAME_FOR_SPOOLER && !rasterized);
    #[cfg(windows)]
    {
        let mut provider = Some(print_ticket_provider());
        let resolved = windows_duplex::job(job);
        craft_print::submit_with_progress(&pdf, &spooled(resolved.as_ref()), &mut |sent, total| {
            drop(provider.take());
            progress(sent, total);
        }).map_err(|e| crate::PrintError::Spool(e.to_string()))
    }
    #[cfg(not(windows))]
    craft_print::submit_with_progress(&pdf, &spooled(job), progress).map_err(|e| crate::PrintError::Spool(e.to_string()))
}

/// Keep the Windows provider lock through job creation only. The pinned native
/// adapter signals progress(0, count) after it has finished the DEVMODE conversion.
#[cfg(windows)]
pub fn submit_progressive(
    pdf: &[u8], job: &Job, progress: &mut dyn FnMut(usize, usize), source: &mut craft_print::SheetSource<'_>, all_replaced: bool,
) -> Result<String, crate::PrintError> {
    if let Some(dll) = missing_print_dll() {
        return Err(unavailable(dll));
    }
    let pdf = spooled_pdf(pdf, crate::font_names::RENAME_FOR_SPOOLER && !all_replaced);
    let mut provider = Some(print_ticket_provider());
    let resolved = windows_duplex::job(job);
    craft_print::submit_sheets(&pdf, &spooled(resolved.as_ref()), &mut |sent, total| {
        drop(provider.take());
        progress(sent, total);
    }, source).map_err(|e| crate::PrintError::Spool(e.to_string()))
}

/// The PDF as the system spooler takes it: with `rename` (Windows), its embedded TrueType and
/// OpenType programs renamed, so Windows can't draw a subset's glyph numbers with an installed
/// font of the same name (#3132, [`crate::font_names`]). A PDF that can't be read back goes as it
/// is: the renaming only protects the text from Windows, and the job shouldn't fail over it.
pub(crate) fn spooled_pdf(pdf: &[u8], rename: bool) -> std::borrow::Cow<'_, [u8]> {
    if !rename {
        return std::borrow::Cow::Borrowed(pdf);
    }
    match crate::font_names::distinct(pdf) {
        Ok(Some(renamed)) => std::borrow::Cow::Owned(renamed),
        Ok(None) | Err(_) => std::borrow::Cow::Borrowed(pdf),
    }
}

/// Opens the printer driver's native Printing Preferences window (Windows `printui.dll`).
pub fn open_printer_preferences(printer: &str) -> Result<(), crate::PrintError> {
    craft_print::open_printer_preferences(printer).map_err(|e| crate::PrintError::Spool(e.to_string()))
}

/// A named paper with dimensions in points `(width, height)`.
pub type Paper = (String, (f64, f64));

/// The paper sizes supported by `printer` as reported by the system / printer driver.
/// Empty when the printer reports none or on platforms where driver capabilities are not queried.
#[cfg(windows)]
pub fn printer_papers(printer: &str) -> Vec<Paper> {
    // A call into a missing delay-loaded PrintTicket DLL would terminate the process (#2630).
    if missing_print_dll().is_some() {
        return Vec::new();
    }
    let _provider = print_ticket_provider();
    printer_papers_internal(printer)
}

#[cfg(windows)]
fn printer_papers_internal(printer: &str) -> Vec<Paper> {
    #[cfg(test)]
    PRINTER_BACKEND_CALLS.with(|c| c.set(c.get().saturating_add(1)));
    use winprint::ticket::{FeatureOptionPack as _, FeatureOptionPackWithPredefined as _};
    let Ok(devices) = winprint::printer::PrinterDevice::all() else { return Vec::new() };
    let Some(device) = devices.into_iter().find(|d| d.name() == printer) else { return Vec::new() };
    let Ok(capabilities) = winprint::ticket::PrintCapabilities::fetch(&device) else { return Vec::new() };
    let mut papers = Vec::new();
    for media in capabilities.page_media_sizes() {
        let size = media.size();
        let w_pts = (size.width_in_micron() as f64) * 72.0 / 25_400.0;
        let h_pts = (size.height_in_micron() as f64) * 72.0 / 25_400.0;
        if w_pts.is_finite() && h_pts.is_finite() && w_pts >= 72.0 && h_pts >= 72.0 && w_pts <= 14400.0 && h_pts <= 14400.0 {
            let name = media.display_name().map(str::to_string).unwrap_or_else(|| {
                if let Some(predefined) = media.as_predefined_name() { format!("{predefined:?}") } else { format!("{w_pts:.1} x {h_pts:.1} pt") }
            });
            let w_pts = (w_pts * 100.0).round() / 100.0;
            let h_pts = (h_pts * 100.0).round() / 100.0;
            if !papers.iter().any(|(n, (w, h)): &(String, (f64, f64))| n == &name && (*w - w_pts).abs() < 0.1 && (*h - h_pts).abs() < 0.1) {
                papers.push((name, (w_pts, h_pts)));
            }
        }
    }
    papers
}

/// The paper sizes supported by `printer` on CUPS: its PPD's (see [`cups_paper_info`]); none on
/// the web.
#[cfg(not(windows))]
pub fn printer_papers(printer: &str) -> Vec<Paper> {
    cups_paper_info(printer).0
}

/// CUPS: the papers of the queue's PPD, each named by the driver's label, and its
/// `*DefaultPageSize` one (the stock a label printer is set up for, an office printer's tray
/// paper); none for a queue without a PPD and on the web. A job on one of them is fed it under
/// the PPD's own keyword ([`with_ppd_media`]).
#[cfg(not(windows))]
fn cups_paper_info(printer: &str) -> (Vec<Paper>, Option<Paper>) {
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        cups_paper_info_in(printer, std::path::Path::new("/etc/cups/ppd"))
    }
    #[cfg(not(all(unix, not(target_arch = "wasm32"))))]
    {
        let _ = printer;
        (Vec::new(), None)
    }
}

/// [`cups_paper_info`] with the PPD directory supplied, so tests need no system queue.
#[cfg(all(unix, not(target_arch = "wasm32")))]
pub(crate) fn cups_paper_info_in(printer: &str, ppd_dir: &std::path::Path) -> (Vec<Paper>, Option<Paper>) {
    let papers = ppd_papers_in(printer, ppd_dir);
    let default = papers.iter().find(|p| p.default).map(|p| (p.label.clone(), p.size));
    (papers.into_iter().map(|p| (p.label, p.size)).collect(), default)
}

/// A paper of a PPD: one `*PaperDimension` entry.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PpdPaper {
    /// The driver's keyword for it (`Letter`, `w288h432`), which a job's `media` names.
    pub key: String,
    /// What the driver calls it (`US Letter`); the keyword when it gives no name.
    pub label: String,
    /// Width and height in points as the driver feeds it: a label's width is across the feed,
    /// so a 2.25 × 1.25 in label and a 1.25 × 2.25 in one are different stock.
    pub size: (f64, f64),
    /// Whether it is the PPD's `*DefaultPageSize`.
    pub default: bool,
}

/// The papers of the queue's PPD in `ppd_dir`; none when the destination is not a plain name or
/// its queue has no PPD.
#[cfg(all(unix, not(target_arch = "wasm32")))]
fn ppd_papers_in(printer: &str, ppd_dir: &std::path::Path) -> Vec<PpdPaper> {
    queue_of(printer).and_then(|queue| read_ppd(ppd_dir, queue)).map(|ppd| parse_ppd_papers(&ppd_text(&ppd))).unwrap_or_default()
}

/// The largest side a PPD paper may have, in points: PDF's own page limit (200 inches).
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
const MAX_PAPER_SIDE: f64 = 14_400.0;
/// How many papers a PPD may list (PPDs are text files from the printer vendor).
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
const MAX_PAPERS: usize = 400;

/// The paper sizes a PPD offers: its `*PaperDimension key/label: "width height"` entries in
/// file order and as written, each named by its own label, else its `*PageSize` label, else the
/// keyword, the `*DefaultPageSize` one marked as the default. Custom-size placeholders,
/// translations (`*fr.PaperDimension`), repeated keywords, keywords that could not be passed as
/// a CUPS option value, and sizes outside 1 pt to 200 in are left out. Lenient: malformed lines
/// are skipped.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn parse_ppd_papers(ppd: &str) -> Vec<PpdPaper> {
    // A keyword goes to `lp -o media=<keyword>`: no space, quote, separator or `=`.
    let keyword = |s: &str| {
        !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b':' | b'=' | b'"' | b'\'' | b'\\' | b','))
    };
    // `*Prefix key/label: value` → (key, label, value), the label falling back to the key.
    let entry = |line: &str, prefix: &str| -> Option<(String, String, String)> {
        let (head, value) = line.trim_end_matches('\r').strip_prefix(prefix)?.split_once(':')?;
        let head = head.trim();
        let (key, label) = match head.split_once('/') {
            Some((k, l)) if !l.trim().is_empty() => (k.trim(), l.trim()),
            Some((k, _)) => (k.trim(), k.trim()),
            None => (head, head),
        };
        keyword(key).then(|| (key.to_string(), label.to_string(), value.trim().to_string()))
    };
    let mut names: std::collections::BTreeMap<String, String> = Default::default();
    for line in ppd.lines() {
        if let Some((key, label, _)) = entry(line, "*PageSize ")
            && label != key
        {
            names.entry(key).or_insert(label);
        }
    }
    let default_key = ppd
        .lines()
        .find_map(|line| line.trim_end_matches('\r').strip_prefix("*DefaultPageSize:").map(str::trim))
        .filter(|k| keyword(k))
        .map(str::to_string);
    let fits = |v: f64| v.is_finite() && (1.0..=MAX_PAPER_SIDE).contains(&v);
    let mut out: Vec<PpdPaper> = Vec::new();
    for line in ppd.lines() {
        if out.len() >= MAX_PAPERS {
            break;
        }
        let Some((key, label, value)) = entry(line, "*PaperDimension ") else { continue };
        if key.starts_with("Custom") || out.iter().any(|p| p.key == key) {
            continue;
        }
        let mut sides = value.trim_matches('"').split_whitespace().map(|v| v.parse::<f64>().ok());
        let (Some(Some(w)), Some(Some(h))) = (sides.next(), sides.next()) else { continue };
        if !fits(w) || !fits(h) {
            continue;
        }
        let label = if label == key { names.get(&key).cloned().unwrap_or(label) } else { label };
        let default = default_key.as_deref() == Some(key.as_str());
        out.push(PpdPaper { key, label, size: (w, h), default });
    }
    out
}

/// The paper of `papers` of this size, within half a point a side: the one fed that way round
/// first (a label's width is its width across the feed), else the one fed the other way round.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn ppd_paper_of_size(papers: &[PpdPaper], (w, h): (f64, f64)) -> Option<&PpdPaper> {
    let same = |p: &&PpdPaper, (w, h): (f64, f64)| (p.size.0 - w).abs() <= 0.5 && (p.size.1 - h).abs() <= 0.5;
    papers.iter().find(|p| same(p, (w, h))).or_else(|| papers.iter().find(|p| same(p, (h, w))))
}

/// How far a side of a PPD paper may be from a standard name's nominal size and still be that
/// paper: Adobe's 5 points, which CUPS also uses to find the PPD size for a media name. A driver
/// may measure a stock in millimetres (a "4 × 6 in" label of 102 × 152 mm is 1.1 pt off), and
/// neighbouring label sizes differ by more.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
const NOMINAL_SIZE_EPSILON: f64 = 5.0;

/// The paper of `papers` nearest a nominal size, within [`NOMINAL_SIZE_EPSILON`] a side, fed
/// either way round; on a tie the one fed that way round, then the first.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn ppd_paper_near_size(papers: &[PpdPaper], (w, h): (f64, f64)) -> Option<&PpdPaper> {
    let off = |p: &PpdPaper, (w, h): (f64, f64)| {
        let (dw, dh) = ((p.size.0 - w).abs(), (p.size.1 - h).abs());
        (dw <= NOMINAL_SIZE_EPSILON && dh <= NOMINAL_SIZE_EPSILON).then_some(dw + dh)
    };
    let fed_as_is = papers.iter().filter_map(|p| Some((off(p, (w, h))?, 0, p)));
    let turned = papers.iter().filter_map(|p| Some((off(p, (h, w))?, 1, p)));
    fed_as_is.chain(turned).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, _, p)| p)
}

/// The size in points that a standard media name stands for: one of [`crate::cups_media`]'s
/// names, a PPD-style `w<width>h<height>` in points, or a PWG 5101.1 self-describing name
/// (`na_index-4x6_4x6in`, `iso_a6_105x148mm`). `None` for any other name.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn nominal_media_size(media: &str) -> Option<(f64, f64)> {
    let sides = |s: &str, x: char, scale: f64| {
        let (w, h) = s.split_once(x)?;
        let (w, h) = (w.parse::<f64>().ok()? * scale, h.parse::<f64>().ok()? * scale);
        (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
    };
    if let Some(index) = (0..crate::PAPERS.len()).find(|&i| crate::cups_media(i).is_some_and(|m| m.eq_ignore_ascii_case(media))) {
        return crate::PAPERS.get(index).map(|(_, size)| *size);
    }
    if let Some(size) = media.strip_prefix('w').and_then(|s| sides(s, 'h', 1.0)) {
        return Some(size);
    }
    let (class_name, dims) = media.rsplit_once('_')?;
    if !class_name.contains('_') {
        return None;
    }
    if let Some(dims) = dims.strip_suffix("in") {
        return sides(dims, 'x', 72.0);
    }
    sides(dims.strip_suffix("mm")?, 'x', 72.0 / 25.4)
}

/// CUPS: the job with its `media` named by the printer's own PPD keyword when it names one of
/// the PPD's papers by its label (as [`printer_papers`] lists them), as `Custom.<w>x<h>` points
/// of one of their sizes ([`crate::custom_media`]), or by a standard name of one of their sizes
/// ([`nominal_media_size`], such as the `w288h432` of PdfCraft's 4 × 6 in label). Fed under the
/// PPD's keyword, the paper is the driver's own: a driver may take no custom sizes, and a label
/// printer's stock is set up under its keyword. A keyword the PPD has, any other value, a job
/// without `media` and one for the default destination go as they are.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
pub(crate) fn with_ppd_media(job: &Job, papers: impl FnOnce(&str) -> Vec<PpdPaper>) -> Job {
    let mut job = job.clone();
    let Some(printer) = job.printer.clone() else { return job };
    let Some(media) = job.options.iter_mut().rev().find(|(k, _)| k.eq_ignore_ascii_case("media")) else { return job };
    let papers = papers(&printer);
    if papers.iter().any(|p| p.key == media.1) {
        return job;
    }
    let custom =
        media.1.strip_prefix("Custom.").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)));
    let paper = papers
        .iter()
        .find(|p| p.label == media.1)
        .or_else(|| custom.and_then(|size| ppd_paper_of_size(&papers, size)))
        .or_else(|| nominal_media_size(&media.1).and_then(|size| ppd_paper_near_size(&papers, size)));
    if let Some(paper) = paper {
        media.1 = paper.key.clone();
    }
    job
}

/// Match `paper_pts` against detected driver `papers` within a 1.0 pt tolerance.
#[cfg(windows)]
fn resolve_paper_name(papers: &[Paper], paper_pts: (f64, f64)) -> Paper {
    let w_pts = (paper_pts.0 * 100.0).round() / 100.0;
    let h_pts = (paper_pts.1 * 100.0).round() / 100.0;
    let name = papers
        .iter()
        .find(|(_, (w, h))| ((*w - w_pts).abs() <= 1.0 && (*h - h_pts).abs() <= 1.0) || ((*w - h_pts).abs() <= 1.0 && (*h - w_pts).abs() <= 1.0))
        .map(|(n, _)| n.clone())
        .or_else(|| crate::matching_paper(paper_pts).and_then(|idx| crate::PAPERS.get(idx).map(|(n, _)| n.to_string())))
        .unwrap_or_default();
    (name, (w_pts, h_pts))
}

/// The default paper size configured for `printer` in the printer properties / DEVMODE.
/// Returns `Some((name, (width, height)))` if readable.
pub fn printer_default_paper(printer: &str) -> Option<Paper> {
    printer_paper_info(printer).1
}

/// Reads the supported paper sizes and the default paper size configured for `printer`.
pub fn printer_paper_info(printer: &str) -> (Vec<Paper>, Option<Paper>) {
    if missing_print_dll().is_some() {
        return (Vec::new(), None);
    }
    #[cfg(windows)]
    let _provider = print_ticket_provider();
    #[cfg(windows)]
    let papers = printer_papers_internal(printer);
    #[cfg(not(windows))]
    let (papers, cups_default) = cups_paper_info(printer);
    #[cfg(windows)]
    let default_paper = {
        let settings = craft_print::rgb::default_settings(printer).ok();
        let page = settings.as_ref().and_then(|s| craft_print::rgb::page(printer, Some(s)).ok());
        page.map(|p| resolve_paper_name(&papers, p.paper))
    };
    #[cfg(not(windows))]
    let default_paper = cups_default;
    (papers, default_paper)
}

/// Shows the printer driver's Page Setup / DocumentProperties dialog (Windows).
///
/// Returns the paper size and orientation selected by the user. Other per-job driver
/// settings (such as tray or quality) are not captured; general driver settings should
/// be configured through [`open_printer_preferences`] (Properties…).
pub fn show_printer_properties(printer: &str, parent: Option<isize>) -> Result<Option<Paper>, crate::PrintError> {
    if let Some(dll) = missing_print_dll() {
        return Err(unavailable(dll));
    }
    #[cfg(windows)]
    {
        let devmode = match craft_print::rgb::settings_dialog(printer, None, parent) {
            Ok(Some(dm)) => dm,
            Ok(None) => return Ok(None),
            Err(_) => {
                open_printer_preferences(printer)?;
                return Ok(None);
            }
        };
        let page = craft_print::rgb::page(printer, Some(&devmode)).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
        let papers = printer_papers(printer);
        Ok(Some(resolve_paper_name(&papers, page.paper)))
    }
    #[cfg(not(windows))]
    {
        let _ = (printer, parent);
        Ok(None)
    }
}

/// Native per-job preferences seeded from PdfCraft, not persistent Windows defaults.
#[cfg(windows)]
pub struct QualityDriverSelection {
    pub settings: DriverSettings,
    pub duplex: Option<Duplex>,
    pub copies: Option<u32>,
    pub collate: Option<bool>,
}

#[cfg(windows)]
pub fn quality_turbo_driver_dialog(printer: &str, parent: Option<isize>, duplex: Option<Duplex>, copies: u32, collate: bool, previous: Option<&DriverSettings>) -> Result<Option<QualityDriverSelection>, crate::PrintError> {
    if let Some(dll) = missing_print_dll() { return Err(unavailable(dll)); }
    let _provider = print_ticket_provider();
    let defaults = match previous.filter(|s| s.printer() == printer) {
        Some(s) => s.dev_mode().clone(),
        None => craft_print::rgb::default_settings(printer).map_err(|e| crate::PrintError::Spool(e.to_string()))?,
    };
    let input = windows_duplex::dialog_settings(&defaults, duplex, copies, collate)?;
    let Some(output) = craft_print::rgb::settings_dialog(printer, Some(&input), parent).map_err(|e| crate::PrintError::Spool(e.to_string()))? else { return Ok(None); };
    let (copies, collate) = windows_duplex::dialog_counts(&output);
    Ok(Some(QualityDriverSelection { duplex: windows_duplex::duplex(&output)?, copies, collate, settings: DriverSettings::new(printer, output) }))
}

/// The PPD language codes (`*cupsLanguages`, the `ll` of `*ll.Translation`) to try for a UI
/// language code, most specific first: `pt-br` → `pt_BR`, `pt`; `zh-hans` → `zh_CN`, `zh`.
// Read only by the CUPS path; the tests exercise it everywhere.
#[cfg_attr(not(all(unix, not(target_arch = "wasm32"))), allow(dead_code))]
fn ppd_languages(lang: &str) -> Vec<String> {
    let lang = lang.to_ascii_lowercase();
    let mut parts = lang.split(['-', '_']).filter(|p| !p.is_empty());
    let Some(primary) = parts.next() else {
        return Vec::new();
    };
    let region = match (primary, parts.next()) {
        ("zh", Some("hans")) => Some("CN".to_string()),
        ("zh", Some("hant")) => Some("TW".to_string()),
        (_, Some(r)) if r.len() == 2 => Some(r.to_ascii_uppercase()),
        _ => None,
    };
    region.map(|r| format!("{primary}_{r}")).into_iter().chain(std::iter::once(primary.to_string())).collect()
}

/// Give `options` the driver's own names in `lang` from the PPD's localization lines
/// (`*ll.Translation Key/Label: ""` for options and groups, `*ll.Key choice/Label: ""` for
/// choices). Each line is read as UTF-8 on its own: drivers write them so in files whose other
/// text is Latin-1. Names with no translation, or an empty one, stay as they are.
// Read only by the CUPS path; the tests exercise it everywhere.
#[cfg_attr(not(all(unix, not(target_arch = "wasm32"))), allow(dead_code))]
pub(crate) fn localize(options: &mut [PrinterOption], ppd: &[u8], lang: &str) {
    use std::collections::HashMap;
    let Some(code) = ppd_languages(lang).into_iter().find(|code| {
        let prefix = format!("*{code}.");
        ppd.split(|b| *b == b'\n').any(|l| l.starts_with(prefix.as_bytes()))
    }) else {
        return;
    };
    if code == "en" {
        return;
    }
    let prefix = format!("*{code}.");
    let mut names: HashMap<String, String> = HashMap::new();
    let mut choices: HashMap<(String, String), String> = HashMap::new();
    let mut groups: HashMap<String, String> = HashMap::new();
    for line in ppd.split(|b| *b == b'\n') {
        let Some(text) = std::str::from_utf8(line).ok() else {
            continue;
        };
        let text = text.trim_end_matches('\r');
        if let Some(rest) = text.strip_prefix("*OpenGroup:") {
            // Group label → keyword, since options carry their group's label.
            let rest = rest.trim();
            if let Some((key, label)) = rest.split_once('/') {
                groups.insert(label.trim().to_string(), key.trim().to_string());
            }
            continue;
        }
        let Some(rest) = text.strip_prefix(prefix.as_str()) else {
            continue;
        };
        let Some((head, _)) = rest.split_once(':') else {
            continue;
        };
        let Some((main, spec)) = head.split_once(' ') else {
            continue;
        };
        let Some((key, label)) = spec.split_once('/') else {
            continue;
        };
        let label = label.trim();
        if label.is_empty() {
            continue;
        }
        if main == "Translation" {
            names.insert(key.trim().to_string(), label.to_string());
        } else {
            choices.insert((main.to_string(), key.trim().to_string()), label.to_string());
        }
    }
    for o in options.iter_mut() {
        if let Some(label) = names.get(&o.key) {
            o.label = label.clone();
        }
        if let Some(label) = groups.get(&o.group).and_then(|key| names.get(key)) {
            o.group = label.clone();
        }
        for (choice, label) in o.choices.iter_mut() {
            if let Some(t) = choices.get(&(o.key.clone(), choice.clone())) {
                *label = t.clone();
            }
        }
    }
}

#[cfg(windows)]
pub fn quality_quick_apply(printer: &str, previous: Option<&DriverSettings>, key: &str, value: &str) -> Result<DriverSettings, crate::PrintError> {
    if let Some(dll) = missing_print_dll() { return Err(unavailable(dll)); }
    let _guard = print_ticket_provider();
    craft_print::quality_quick_apply(printer, previous, key, value).map_err(|e| crate::PrintError::Spool(e.to_string()))
}
#[cfg(windows)]
pub fn quality_quick_options(printer: &str, previous: Option<&DriverSettings>) -> Vec<PrinterOption> {
    if missing_print_dll().is_some() { return Vec::new(); }
    let _guard = print_ticket_provider();
    craft_print::quality_quick_options(printer, previous)
}

#[cfg(windows)]
pub fn quality_profile_bytes(settings: &DriverSettings) -> Vec<u8> {
    settings.dev_mode().as_bytes().to_vec()
}

/// Restore the entire native DEVMODE, including the manufacturer's private fields.
/// Reject malformed or incompatible blobs rather than silently using the queue defaults.
#[cfg(windows)]
pub fn quality_profile_restore(printer: &str, bytes: Vec<u8>) -> Result<DriverSettings, crate::PrintError> {
    if let Some(dll) = missing_print_dll() { return Err(unavailable(dll)); }
    let _guard = print_ticket_provider();
    let dm = rgb::DevMode::from_bytes(bytes).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    let current = rgb::default_settings(printer).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    // Device name, DEVMODE specification/driver versions, public and private sizes.
    // A driver replacement may invalidate its private data even for the same queue.
    if dm.as_bytes().get(..72) != current.as_bytes().get(..72) {
        return Err(crate::PrintError::Spool("Perfil incompatível com a versão atual do driver".into()));
    }
    rgb::page(printer, Some(&dm)).map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    Ok(DriverSettings::new(printer, dm))
}

#[cfg(windows)]
pub fn quality_epson_ui_profile(printer: &str, preset: &str, previous: Option<&DriverSettings>) -> Result<DriverSettings, crate::PrintError> {
    use std::os::windows::process::CommandExt;
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let input = previous.filter(|s| s.printer() == printer).map(quality_profile_bytes).unwrap_or_default();
    let hex = input.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("");
    let mut child = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("quality_epson_ui.ps1")])
        .env("QUALITY_PRINTER", printer).env("QUALITY_PRESET", preset).env("QUALITY_DM", hex)
        .stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x08000000)
        .spawn().map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    let mut out = child.stdout.take().expect("piped stdout");
    let mut err = child.stderr.take().expect("piped stderr");
    let output = std::thread::spawn(move || { let mut b = Vec::new(); out.read_to_end(&mut b).map(|_| b) });
    let errors = std::thread::spawn(move || { let mut b = Vec::new(); err.read_to_end(&mut b).map(|_| b) });
    let deadline = Instant::now() + Duration::from_secs(25);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| crate::PrintError::Spool(e.to_string()))? { break status; }
        if Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return Err(crate::PrintError::Spool("Tempo limite do driver Epson".into())); }
        std::thread::sleep(Duration::from_millis(50));
    };
    let raw = output.join().map_err(|_| crate::PrintError::Spool("Falha na leitura".into()))?.map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    let diagnostic = errors.join().map_err(|_| crate::PrintError::Spool("Falha na leitura".into()))?.map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    if !status.success() { return Err(crate::PrintError::Spool(String::from_utf8_lossy(&diagnostic).into_owned())); }
    let raw = String::from_utf8_lossy(&raw); let raw = raw.trim();
    if raw.len() % 2 != 0 || !raw.is_ascii() { return Err(crate::PrintError::Spool("Resposta inválida do driver".into())); }
    let bytes = (0..raw.len()).step_by(2).map(|i| u8::from_str_radix(&raw[i..i+2],16)).collect::<Result<Vec<_>,_>>().map_err(|e| crate::PrintError::Spool(e.to_string()))?;
    quality_profile_restore(printer, bytes)
}
