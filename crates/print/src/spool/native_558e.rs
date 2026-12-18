//! The Windows PrintDocument route verified physically on the shop's 558e.
use super::{Duplex, Job, Scaling};
use crate::PrintError;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

fn err(e: impl std::fmt::Display) -> PrintError {
    PrintError::Spool(format!("Konica 558e V42: {e}"))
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
pub(super) fn submit(pdf: &[u8], job: &Job, progress: &mut dyn FnMut(usize, usize)) -> Result<String, PrintError> {
    let queue = job.printer.as_deref().ok_or_else(|| err("fila nao selecionada"))?;
    let root = std::env::var_os("SystemRoot").ok_or_else(|| err("SystemRoot indisponivel"))?;
    let exe = std::path::PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let profile = job.driver_settings.as_ref().filter(|s| s.printer() == queue)
        .map(super::quality_profile_bytes).unwrap_or_default();
    if profile.len() > 1_048_576 { return Err(err("perfil muito grande")); }
    let duplex = match job.duplex { None => "default", Some(Duplex::Off) => "off", Some(Duplex::LongEdge) => "long", Some(Duplex::ShortEdge) => "short" };
    let mut child = Command::new(exe)
        .args(["-NoProfile", "-NonInteractive", "-STA", "-EncodedCommand"])
        .arg(encoded_command(include_str!("quality_native_558e.ps1")))
        .creation_flags(0x08000000)
        .env("Q42_QUEUE", queue).env("Q42_TITLE", &job.title)
        .env("Q42_COPIES", job.copies.clamp(1,999).to_string())
        .env("Q42_COLLATE", if job.collate {"1"} else {"0"})
        .env("Q42_DUPLEX", duplex).env("Q42_EXACT", if job.scaling == Scaling::Exact {"1"} else {"0"})
        .env_remove("Q42_TEST_OUTPUT")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(err)?;
    let mut stderr = child.stderr.take().expect("piped stderr");
    let reader = std::thread::spawn(move || { let mut out = Vec::new(); let _ = stderr.read_to_end(&mut out); out });
    let mut stdin = child.stdin.take().expect("piped stdin");
    let written = stdin.write_all(&(profile.len() as u32).to_le_bytes()).and_then(|()| stdin.write_all(&profile)).and_then(|()| stdin.write_all(pdf));
    drop(stdin);
    let mut sent = 0;
    let mut total = 0;
    let mut done = false;
    for line in BufReader::new(child.stdout.take().expect("piped stdout")).lines().map_while(Result::ok) {
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["PAGE", n, t] => if let (Ok(n), Ok(t)) = (n.parse::<usize>(), t.parse::<usize>()) { sent=n; total=t; progress(n,t); },
            ["DONE", n] => { done = n.parse::<usize>().ok() == Some(sent); },
            _ => {}
        }
    }
    let status = child.wait().map_err(err)?;
    let diagnostic = reader.join().unwrap_or_default();
    if !status.success() || written.is_err() || !done || sent == 0 || sent != total {
        return Err(err(format!("envio incompleto ({sent}/{total}); verifique a fila antes de repetir. {}", String::from_utf8_lossy(&diagnostic).trim())));
    }
    Ok(format!("{sent} folha(s) enviada(s) ao spool pelo Windows (nativo 558e)"))
}
