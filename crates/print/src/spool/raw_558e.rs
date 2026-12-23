//! The physically tested RAW PDF path: a single Winspool job, unchanged bytes.
//! It is opt-in by the caller's layout checks and restricted to the tested queue.
use super::{Duplex, Job};
use crate::PrintError;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const QUEUE: &str = "KONICA 558e - Preto e branco";

// No printing after an uncertain RAW submission. None is reserved for a
// known pre-submission incompatibility, for which the V46 BAT route is safe.
pub(super) fn submit(pdf: &[u8], job: &Job, pages: usize, progress: &mut dyn FnMut(usize,usize)) -> Result<Option<String>, PrintError> {
    let Some(queue) = job.printer.as_deref() else { return Ok(None) };
    if !queue.eq_ignore_ascii_case(QUEUE) || job.copies != 1 || job.duplex != Some(Duplex::Off)
        || job.driver_settings.is_some() || pages == 0 || !matches!(pdf.get(..8), Some(h) if h.starts_with(b"%PDF-1.") && matches!(h[7], b'0'..=b'7'))
        || std::env::var("PDFCRAFT_RAW_558E").as_deref() == Ok("0")
    {
        return Ok(None);
    }
    let Ok(exe) = std::env::current_exe() else { return Ok(None) };
    let Some(dir) = exe.parent() else { return Ok(None) };
    let helper = dir.join("QualityRaw558e.exe");
    let mut child = match Command::new(helper)
        .arg(queue).arg(&job.title).arg(pdf.len().to_string())
        .creation_flags(0x08000000)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
    {
        Ok(child) => child,
        Err(error) => {
            log::warn!("V47 RAW: helper indisponivel antes do envio, usando BAT: {error}");
            return Ok(None);
        }
    };
    let written = child.stdin.take().map_or_else(
        || Err(std::io::Error::other("stdin indisponivel")),
        |mut input| input.write_all(pdf),
    );
    let output = child.wait_with_output().map_err(|e| PrintError::Spool(format!("V47 RAW: estado de envio incerto; verifique a fila: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(20) && stdout.starts_with("UNAVAILABLE ") {
        log::info!("V47 RAW: {}. Usando BAT 600 DPI.",stdout.trim());
        return Ok(None);
    }
    let fields: Vec<_> = stdout.split_whitespace().collect();
    if output.status.success() && written.is_ok() {
        if let ["OK", number, count, ms] = fields.as_slice()
            && number.parse::<u32>().is_ok_and(|n| n > 0)
            && count.parse::<usize>().ok() == Some(pdf.len())
            && ms.parse::<u64>().is_ok()
        {
            log::info!("V47 RAW PDF: job={number}; bytes={count}; envio={ms}ms; paginas={pages}");
            progress(pages,pages);
            return Ok(Some(format!("V47 RAW PDF: {pages} paginas / {count} bytes enviados ao spool (job {number}, {ms} ms).")));
        }
    }
    Err(PrintError::Spool(format!("V47 RAW: envio nao confirmado; nao reenviado automaticamente. Verifique a fila. {}",stderr.trim())))
}
