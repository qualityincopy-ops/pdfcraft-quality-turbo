//! One RAW PDF/PJL spool job for the tested Konica 558e driver.
//! No automatic fallback after rejection or uncertain submission.
use super::{Duplex, Job};
use crate::PrintError;
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn failure(reason: impl std::fmt::Display) -> PrintError {
    PrintError::Spool(format!("V48 RAW: {reason}"))
}
pub(super) fn submit(pdf: &[u8], job: &Job, pages: usize, progress: &mut dyn FnMut(usize,usize)) -> Result<String, PrintError> {
    let queue = job.printer.as_deref().ok_or_else(|| failure("fila não selecionada"))?;
    if !super::native_558e_name(queue) || job.copies != 1 || pages == 0 || !pdf.starts_with(b"%PDF-") {
        return Err(failure("trabalho PDF inválido para a fila RAW 558e"));
    }
    // PJL carries the chosen binding. None (driver default) is made simplex, the
    // shop's required default; the Windows DEVMODE is not a RAW-job ticket.
    let side = match job.duplex {
        Some(Duplex::LongEdge) => "long",
        Some(Duplex::ShortEdge) => "short",
        _ => "off",
    };
    let overhead: usize = match side { "long" => 145, "short" => 146, _ => 119 };
    let wire_len = pdf.len().checked_add(overhead).ok_or_else(|| failure("arquivo grande demais"))?;
    let executable = std::env::current_exe().map_err(failure)?;
    let dir = executable.parent().ok_or_else(|| failure("pasta do programa indisponível"))?;
    let helper = dir.join("QualityRaw558e.exe");
    let mut child = Command::new(&helper)
        .arg(queue).arg(&job.title).arg(pdf.len().to_string()).arg(side)
        .creation_flags(0x08000000)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        .map_err(|e| failure(format!("auxiliar QualityRaw558e.exe indisponível; extraia o ZIP completo: {e}. Nenhum reenvio.")))?;
    let written = child.stdin.take().map_or_else(
        || Err(std::io::Error::other("stdin indisponível")),
        |mut input| input.write_all(pdf),
    );
    let output = child.wait_with_output().map_err(|e| failure(format!("estado de envio incerto; confira a fila: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(20) && stdout.starts_with("UNAVAILABLE ") {
        return Err(failure(format!("não enviado: {}. Nenhum fallback automático.",stdout.trim_start_matches("UNAVAILABLE ").trim())));
    }
    let fields: Vec<_> = stdout.split_whitespace().collect();
    if output.status.success() && written.is_ok() {
        if let ["OK", number, count, ms, wire] = fields.as_slice()
            && number.parse::<u32>().is_ok_and(|n| n > 0)
            && count.parse::<usize>().ok() == Some(pdf.len())
            && wire.parse::<usize>().ok() == Some(wire_len)
            && ms.parse::<u64>().is_ok()
        {
            log::info!("V48 RAW PDF/PJL: job={number}; pdf={count}; wire={wire}; envio={ms}ms; paginas={pages}; duplex={side}");
            progress(pages,pages);
            let firmware = if matches!(pdf.get(..8), Some(h) if h.starts_with(b"%PDF-1.") && matches!(h[7], b'0'..=b'7')) {
                ""
            } else { " PDF fora das versões 1.x testadas: confira a saída física." };
            return Ok(format!("V48 RAW: {pages} página(s), um trabalho Windows {number}, {ms} ms de envio ({wire} bytes), modo {side}.{firmware}"));
        }
    }
    Err(failure(format!("envio não confirmado; não reenviado automaticamente. Confira a fila. {}",stderr.trim())))
}
