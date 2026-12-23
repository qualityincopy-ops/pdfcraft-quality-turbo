//! Unified Windows PrintDocument route based on the shop's successful standalone BAT.
use super::{Duplex, Job};
use crate::PrintError;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn err(e: impl std::fmt::Display) -> PrintError {
    PrintError::Spool(format!("Konica 558e V46: {e}"))
}
// Private per-job directory: snapshot the PDF bytes once and invoke the
// same file-based WinRT loader and ScriptBlock mechanism as the standalone BAT.
struct Stage(std::path::PathBuf);
impl Stage {
    fn new(pdf: &[u8], pages: &[usize], script: &str) -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_nanos();
        for _ in 0..16 {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("pdfcraft-v46-{}-{stamp}-{serial}", std::process::id()));
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    let stage = Self(path);
                    std::fs::write(stage.0.join("document.pdf"), pdf)?;
                    std::fs::write(stage.0.join("engine.ps1"), script)?;
                    let mut selection = Vec::with_capacity(4 + 4 * pages.len());
                    selection.extend_from_slice(&(pages.len() as u32).to_le_bytes());
                    for &page in pages { selection.extend_from_slice(&(page as u32).to_le_bytes()); }
                    std::fs::write(stage.0.join("pages.bin"), selection)?;
                    return Ok(stage);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "temporary print directory unavailable"))
    }
}
impl Drop for Stage {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}
pub(super) fn submit(pdf: &[u8], job: &Job, selection: Option<&[usize]>, paper: Option<(f64,f64)>, orientation: &str, progress: &mut dyn FnMut(usize, usize)) -> Result<String, PrintError> {
    submit_inner(pdf, job, selection, paper, orientation, progress, None)
}
fn submit_inner(pdf: &[u8], job: &Job, selection: Option<&[usize]>, paper: Option<(f64,f64)>, orientation: &str, progress: &mut dyn FnMut(usize, usize), test_output: Option<&std::path::Path>) -> Result<String, PrintError> {
    let queue = job.printer.as_deref().ok_or_else(|| err("fila nao selecionada"))?;
    let root = std::env::var_os("SystemRoot").ok_or_else(|| err("SystemRoot indisponivel"))?;
    let exe = std::path::PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    // Never apply private DEVMODE here: the successful BAT used native defaults.
    let pages = selection.unwrap_or(&[]);
    if pages.len() > 1_000_000 || pages.iter().any(|&p| p > i32::MAX as usize) { return Err(err("selecao invalida")); }
    let (pw, ph) = paper.map_or((0.0,0.0), |(w,h)| (w*100.0/72.0,h*100.0/72.0));
    let duplex = match job.duplex { None => "default", Some(Duplex::Off) => "off", Some(Duplex::LongEdge) => "long", Some(Duplex::ShortEdge) => "short" };
    let script = include_str!("quality_native_558e_v45.ps1");
    log::info!("V46 BAT unico 558e: pages={}, copies={}, duplex={duplex}", pages.len(), job.copies);
    let stage = Stage::new(pdf, pages, script).map_err(err)?;
    let mut command = Command::new(exe);
    command
        .args(["-NoProfile", "-NonInteractive", "-STA", "-Command",
            "& ([scriptblock]::Create([IO.File]::ReadAllText([IO.Path]::Combine($env:Q45_JOB_DIR,'engine.ps1'))))"])
        .env("Q45_JOB_DIR", &stage.0)
        .creation_flags(0x08000000)
        .env("Q42_QUEUE", queue).env("Q42_TITLE", &job.title)
        .env("Q42_COPIES", job.copies.clamp(1,999).to_string())
        .env("Q42_COLLATE", if job.collate {"1"} else {"0"})
        .env("Q42_DUPLEX", duplex)
        .env("Q43_PAPER_W", pw.to_string()).env("Q43_PAPER_H", ph.to_string())
        .env("Q43_ORIENTATION", orientation)
        .env_remove("Q42_TEST_OUTPUT").env_remove("Q44_TEST_OUTPUT")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(output) = test_output {
        if queue != "Microsoft Print to PDF" { return Err(err("fila virtual invalida")); }
        command.env("Q44_TEST_OUTPUT", output).env("Q42_TEST_OUTPUT", output);
    }
    let mut child = command.spawn().map_err(err)?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    let reader = std::thread::spawn(move || { let mut out = Vec::new(); let _ = stderr.read_to_end(&mut out); out });
    let mut sent = 0;
    let mut total = 0;
    let mut done = false;
    let mut blank_samples = 0usize;
    for line in BufReader::new(child.stdout.take().expect("piped stdout")).lines().map_while(Result::ok) {
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["PAGE", n, t, ink] => if let (Ok(n), Ok(t)) = (n.parse::<usize>(), t.parse::<usize>()) {
                if n == sent + 1 && t >= n && (total == 0 || total == t) {
                    sent=n; total=t;
                    log::info!("V46 BAT unico bitmap {n}/{t}: amostras com tinta={ink}");
                    if *ink == "0" {
                        blank_samples += 1;
                        log::warn!("V46 BAT unico: pagina {n} com amostra sem tinta; pode ser pagina vazia original.");
                    }
                    progress(n,t);
                } else { log::error!("V46 progresso nativo fora de ordem: {n}/{t}"); }
            },
            ["START", ..] | ["DETAIL", ..] => log::info!("V46 native {line}"),
            ["DONE", n] => { done = n.parse::<usize>().ok() == Some(sent); },
            _ => {}
        }
    }
    let status = child.wait().map_err(err)?;
    let diagnostic = reader.join().unwrap_or_default();
    if !status.success() || !done || sent == 0 || sent != total || (!pages.is_empty() && sent != pages.len()) {
        return Err(err(format!("envio incompleto ({sent}/{total}); verifique a fila antes de repetir. {}", String::from_utf8_lossy(&diagnostic).trim())));
    }
    let warning = if blank_samples > 0 {
        format!("; ATENÇÃO: {blank_samples} página(s) sem tinta detectada na amostragem; confira o original e a impressão")
    } else { String::new() };
    Ok(format!("{sent} pagina(s) enviada(s) ao spool pelo Windows (V46 BAT UNICO 558e, 600 DPI){warning}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    // Exercise the production Rust -> hidden PowerShell -> PrintDocument bridge.
    // The virtual printer is never substituted for a real selected queue.
    #[test]
    fn quality_v45_bat_bridge() {
        let queue = "Microsoft Print to PDF";
        if !craft_print::printer_queues().iter().any(|p| p.name == queue) {
            eprintln!("Virtual printer unavailable; native output test requires it.");
            return;
        }
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> /Contents 4 0 R >>",
            "<< /Length 25 >>\nstream\n0 g 100 100 400 600 re f\nendstream",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> /Contents 6 0 R >>",
            "<< /Length 25 >>\nstream\n0 g 100 100 100 600 re f\nendstream",
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0];
        for (i,object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i+1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(b"xref\n0 7\n0000000000 65535 f \n");
        for o in offsets.iter().skip(1) {
            pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        let dir = std::env::temp_dir().join(format!("pdfcraft-v46-test-{}",std::process::id()));
        std::fs::create_dir(&dir).expect("fresh test directory");
        let output = dir.join("native.pdf");
        let mut j = Job::default();
        j.printer = Some(queue.into());
        j.title = "V45 BAT integration test".into();
        j.copies = 1;
        let mut progress = Vec::new();
        let result = submit_inner(&pdf, &j, Some(&[1,0]), Some((595.276,841.89)), "auto", &mut |n,t| progress.push((n,t)), Some(&output));
        let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.as_ref().is_ok_and(|s| s.contains("BAT UNICO")), "{result:?}");
        assert_eq!(progress, vec![(1,2),(2,2)]);
        assert!(size > 1000, "empty virtual print");
    }
}
