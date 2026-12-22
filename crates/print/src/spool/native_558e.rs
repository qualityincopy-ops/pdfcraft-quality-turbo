//! The Windows PrintDocument route verified physically on the shop's 558e.
use super::{Duplex, Job};
use crate::PrintError;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn err(e: impl std::fmt::Display) -> PrintError {
    PrintError::Spool(format!("Konica 558e V44: {e}"))
}
// Windows PowerShell's -EncodedCommand is UTF-16LE Base64; no shell quoting or scripts on disk.
fn encoded_command(script: &str) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut result = String::with_capacity(bytes.len().div_ceil(3)*4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for shift in [18,12,6,0] {
            if (shift == 6 && c.len() == 1) || (shift == 0 && c.len() < 3) { result.push('='); }
            else { result.push(char::from(TABLE[((n >> shift) & 63) as usize])); }
        }
    }
    result
}
fn exact_bat(job: &Job, selection: Option<&[usize]>, paper: Option<(f64,f64)>, orientation: &str) -> bool {
    job.copies == 1 && matches!(job.duplex, None | Some(Duplex::Off))
        && selection.is_some_and(|p| p.len() == 1) && orientation == "auto"
        && paper.is_some_and(|(w,h)| (w-595.276).abs() < 3.0 && (h-841.89).abs() < 3.0)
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
    let exact = exact_bat(job, selection, paper, orientation);
    let script = if exact { include_str!("quality_native_558e_exact.ps1") } else { include_str!("quality_native_558e.ps1") };
    log::info!("V44 native 558e: exact BAT={exact}, pages={}, copies={}, duplex={duplex}", pages.len(), job.copies);
    let mut command = Command::new(exe);
    command
        .args(["-NoProfile", "-NonInteractive", "-STA", "-EncodedCommand"])
        .arg(encoded_command(script))
        .creation_flags(0x08000000)
        .env("Q42_QUEUE", queue).env("Q42_TITLE", &job.title)
        .env("Q42_COPIES", job.copies.clamp(1,999).to_string())
        .env("Q42_COLLATE", if job.collate {"1"} else {"0"})
        .env("Q42_DUPLEX", duplex)
        .env("Q43_PAPER_W", pw.to_string()).env("Q43_PAPER_H", ph.to_string())
        .env("Q43_ORIENTATION", orientation)
        .env_remove("Q42_TEST_OUTPUT").env_remove("Q44_TEST_OUTPUT")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(output) = test_output {
        if queue != "Microsoft Print to PDF" { return Err(err("fila virtual invalida")); }
        command.env("Q44_TEST_OUTPUT", output).env("Q42_TEST_OUTPUT", output);
    }
    let mut child = command.spawn().map_err(err)?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    let reader = std::thread::spawn(move || { let mut out = Vec::new(); let _ = stderr.read_to_end(&mut out); out });
    let mut stdin = child.stdin.take().expect("piped stdin");
    let written = stdin.write_all(&(pages.len() as u32).to_le_bytes()).and_then(|()| { for &p in pages { stdin.write_all(&(p as u32).to_le_bytes())?; } Ok(()) }).and_then(|()| stdin.write_all(pdf));
    drop(stdin);
    let mut sent = 0;
    let mut total = 0;
    let mut done = false;
    for line in BufReader::new(child.stdout.take().expect("piped stdout")).lines().map_while(Result::ok) {
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["PAGE", n, t, ink] => if let (Ok(n), Ok(t)) = (n.parse::<usize>(), t.parse::<usize>()) { sent=n; total=t; log::info!("V44 native bitmap {n}/{t}: amostras com tinta={ink}"); progress(n,t); },
            ["START", ..] | ["DETAIL", ..] => log::info!("V44 native {line}"),
            ["DONE", n] => { done = n.parse::<usize>().ok() == Some(sent); },
            _ => {}
        }
    }
    let status = child.wait().map_err(err)?;
    let diagnostic = reader.join().unwrap_or_default();
    if !status.success() || written.is_err() || !done || sent == 0 || sent != total {
        return Err(err(format!("envio incompleto ({sent}/{total}); verifique a fila antes de repetir. {}", String::from_utf8_lossy(&diagnostic).trim())));
    }
    Ok(format!("{sent} folha(s) enviada(s) ao spool pelo Windows (V44 {})", if exact {"BAT EXATO 558e"} else {"BAT multipagina 558e"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quality_v44_exact_bat_selection() {
        let mut j = Job::default();
        j.copies = 1;
        let paper = Some((595.276,841.89));
        assert!(exact_bat(&j, Some(&[2]), paper, "auto"));
        assert!(!exact_bat(&j, Some(&[0,1]), paper, "auto"));
        j.duplex = Some(Duplex::LongEdge);
        assert!(!exact_bat(&j, Some(&[0]), paper, "auto"));
    }
    // Exercise the production Rust -> hidden PowerShell -> PrintDocument bridge.
    // The virtual printer is never substituted for a real selected queue.
    #[test]
    fn quality_v44_exact_bat_bridge() {
        let queue = "Microsoft Print to PDF";
        if !craft_print::printer_queues().iter().any(|p| p.name == queue) {
            eprintln!("Virtual printer unavailable; native output test requires it.");
            return;
        }
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> /Contents 4 0 R >>",
            "<< /Length 25 >>\nstream\n0 g 100 100 400 600 re f\nendstream",
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![0];
        for (i,object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i+1).as_bytes());
        }
        let xref = pdf.len();
        pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
        for o in offsets.iter().skip(1) {
            pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
        let dir = std::env::temp_dir().join(format!("pdfcraft-v44-test-{}",std::process::id()));
        std::fs::create_dir(&dir).expect("fresh test directory");
        let output = dir.join("native.pdf");
        let mut j = Job::default();
        j.printer = Some(queue.into());
        j.title = "V44 BAT integration test".into();
        j.copies = 1;
        let mut progress = Vec::new();
        let result = submit_inner(&pdf, &j, Some(&[0]), Some((595.276,841.89)), "auto", &mut |n,t| progress.push((n,t)), Some(&output));
        let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.as_ref().is_ok_and(|s| s.contains("BAT EXATO")), "{result:?}");
        assert_eq!(progress, vec![(1,1)]);
        assert!(size > 1000, "empty virtual print");
    }
}
