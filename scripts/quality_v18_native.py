from pathlib import Path
import os
root=Path(os.environ.get("CARGO_HOME",str(Path.home()/".cargo")))/"git"/"checkouts"
paths=list(root.glob("craft-libs-*/6afe03f*/crates/print/src/lib.rs"))
if len(paths)!=1: raise SystemExit(f"Expected pinned craft-print: {paths}")
p=paths[0]
s=p.read_text(encoding="utf-8")
s += r'''
#[cfg(windows)]
pub use windows::{quality_quick_options, quality_quick_apply, quality_profile_bytes, quality_profile_restore};
'''
p.write_text(s,encoding="utf-8")
p=p.with_name("windows.rs")
s=p.read_text(encoding="utf-8")
s += r'''

pub fn quality_profile_bytes(settings: &crate::DriverSettings) -> Vec<u8> {
    settings.dev_mode().as_bytes().to_vec()
}

pub fn quality_profile_restore(printer: &str, bytes: Vec<u8>) -> Result<crate::DriverSettings, Error> {
    if bytes.len() > 1048576 { return Err(spool_error("Perfil muito grande")); }
    let whole = crate::whole_dev_mode(bytes).ok_or_else(|| spool_error("Perfil DEVMODE inválido"))?;
    let dm = rgb::DevMode::from_bytes(whole).map_err(spool_error)?;
    let current = rgb::default_settings(printer).map_err(spool_error)?;
    let saved = dm.as_bytes();
    let now = current.as_bytes();
    // Reject a changed driver version/structure before handing private bytes to the driver.
    if saved.len() < 76 || now.len() < 76 || saved[64..72] != now[64..72] {
        return Err(spool_error("Versão ou estrutura do driver mudou"));
    }
    Ok(crate::DriverSettings::new(printer, dm))
}

fn quality_id(name: &OwnedName) -> String {
    format!("{}|{}", name.namespace_ref().unwrap_or(""), name.local_name)
}
fn quality_group(feature: &PrintFeature) -> Option<(&'static str, &'static str)> {
    match feature.name.local_name.as_str() {
        "JobInputBin" | "DocumentInputBin" | "PageInputBin" => Some(("source", "Origem do papel")),
        "PageMediaType" => Some(("media", "Tipo de papel")),
        "PageOutputQuality" => Some(("quality", "Qualidade")),
        name => {
            let n = name.to_ascii_lowercase();
            if n.contains("inputbin") || n.contains("papersource") || n.contains("paperfeed") { Some(("source", "Origem do papel")) }
            else if n.contains("mediatype") || n.contains("papertype") { Some(("media", "Tipo de papel")) }
            else if n.contains("printquality") || n.contains("outputquality") { Some(("quality", "Qualidade")) }
            else { None }
        }
    }
}
fn quality_state(device: &PrinterDevice, previous: Option<&crate::DriverSettings>) -> Result<(PrintCapabilities, PrintTicketDocument), Error> {
    let dm = match previous.filter(|s| s.printer() == device.name()) {
        Some(s) => s.dev_mode().clone(),
        None => rgb::default_settings(device.name()).map_err(spool_error)?,
    };
    let ticket = PrintTicket::from_dev_mode(device, dm.as_bytes()).map_err(spool_error)?;
    let xml = PrintCapabilities::fetch_xml_for_ticket(device, Some(&ticket)).map_err(spool_error)?;
    let caps = PrintCapabilities { document: PrintCapabilitiesDocument::parse_from_bytes(xml).map_err(spool_error)? };
    let doc = PrintTicketDocument::parse_from_bytes(ticket.get_xml().to_vec()).map_err(spool_error)?;
    Ok((caps, doc))
}
pub fn quality_quick_options(printer: &str, previous: Option<&crate::DriverSettings>) -> Vec<crate::PrinterOption> {
    // Query the selected queue directly before enumerating PrintTicket devices.
    let native = quality_gdi_options(printer, previous);
    if ["source", "media", "quality"].iter().all(|g| native.iter().any(|o| o.group.as_str() == *g)) { return native; }
    let _guard = print_ticket_provider();
    let Ok(devices) = PrinterDevice::all() else { return native; };
    let Some(device) = devices.into_iter().find(|d| d.name() == printer) else { return native; };
    let Ok((caps, doc)) = quality_state(&device, previous) else { return quality_gdi_options(printer, previous); };
    let mut result = Vec::<crate::PrinterOption>::new();
    for f in &caps.document.features {
        let Some((group, label)) = quality_group(f) else { continue; };
        if result.iter().any(|o| o.group == group) { continue; }
        let key = quality_id(&f.name);
        let current = doc.features.iter().find(|x| quality_id(&x.name) == key)
            .and_then(|x| x.options.first()).and_then(|x| x.name.as_ref()).map(quality_id);
        let mut choices = Vec::new();
        for o in &f.options {
            let Some(name) = &o.name else { continue; };
            if !o.parameters_dependent().is_empty() { continue; }
            let caption = o.properties.iter().find(|p| p.name.local_name == "DisplayName")
                .and_then(|p| p.value.as_ref()).and_then(|v| v.string()).unwrap_or(&name.local_name);
            choices.push((quality_id(name), caption.to_owned()));
        }
        if choices.is_empty() { continue; }
        let default = current.filter(|k| choices.iter().any(|(id,_)| id == k)).unwrap_or_else(|| {
            choices.insert(0, (String::new(), "Configuração atual do driver".into()));
            String::new()
        });
        result.push(crate::PrinterOption { key, label: label.into(), group: group.into(), choices, default });
    }
    for fallback in native {
        if !result.iter().any(|o| o.group == fallback.group) { result.push(fallback); }
    }
    result
}
pub fn quality_quick_apply(printer: &str, previous: Option<&crate::DriverSettings>, key: &str, value: &str) -> Result<crate::DriverSettings, Error> {
    let _guard = print_ticket_provider();
    if key.starts_with("gdi.") { return quality_gdi_apply(printer, previous, key, value); }
    let device = select_device(PrinterDevice::all().map_err(spool_error)?, Some(printer), None)?;
    let (caps, mut doc) = quality_state(&device, previous)?;
    let feature = caps.document.features.iter().find(|f| quality_group(f).is_some() && quality_id(&f.name) == key)
        .ok_or_else(|| spool_error("Opção indisponível nesta impressora"))?;
    let option = feature.options.iter().find(|o| o.name.as_ref().is_some_and(|n| quality_id(n) == value) && o.parameters_dependent().is_empty())
        .ok_or_else(|| spool_error("Valor indisponível no driver"))?;
    let mut updated = feature.clone();
    updated.options = vec![option.clone()];
    updated.properties.clear();
    doc.features.retain(|f| quality_id(&f.name) != key);
    doc.features.push(updated);
    let mut builder = PrintTicketBuilder::new(&device).map_err(spool_error)?;
    builder.merge(PrintTicket::from(doc)).map_err(spool_error)?;
    let ticket = builder.build().map_err(spool_error)?;
    let bytes = ticket.to_dev_mode(&device).map_err(spool_error)?;
    let whole = crate::whole_dev_mode(bytes).ok_or_else(|| spool_error("Configuração inválida do driver"))?;
    let dm = rgb::DevMode::from_bytes(whole).map_err(spool_error)?;
    let verified = PrintTicket::from_dev_mode(&device, dm.as_bytes()).map_err(spool_error)?;
    let verified = PrintTicketDocument::parse_from_bytes(verified.get_xml().to_vec()).map_err(spool_error)?;
    if !verified.features.iter().any(|f| quality_id(&f.name) == key && f.options.iter().any(|o| o.name.as_ref().is_some_and(|n| quality_id(n) == value))) {
        return Err(spool_error("O driver não aceitou a configuração selecionada. Use Propriedades."));
    }
    Ok(crate::DriverSettings::new(printer, dm))
}

fn quality_gdi_call(printer: &str, previous: Option<&crate::DriverSettings>, key: &str, value: &str) -> Result<String, Error> {
    use std::os::windows::process::CommandExt;
    let dm = match previous.filter(|s| s.printer() == printer) {
        Some(s) => s.dev_mode().clone(),
        None => rgb::default_settings(printer).map_err(spool_error)?,
    };
    let hex = dm.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join("");
    let script = r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[System.Text.Encoding]::UTF8
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class QPrint {
[DllImport("winspool.drv", CharSet=CharSet.Unicode, SetLastError=true)] public static extern int DeviceCapabilities(string device,string port,short cap,IntPtr output,IntPtr dm);
[DllImport("winspool.drv", CharSet=CharSet.Unicode, SetLastError=true)] public static extern bool OpenPrinter(string name,out IntPtr handle,IntPtr defaults);
[DllImport("winspool.drv", SetLastError=true)] public static extern bool ClosePrinter(IntPtr handle);
[DllImport("winspool.drv", CharSet=CharSet.Unicode, SetLastError=true)] public static extern int DocumentProperties(IntPtr hwnd,IntPtr handle,string name,IntPtr output,IntPtr input,int mode);
}
'@
$p=$env:QUALITY_PRINTER
$port=$null
try { $port=(Get-Printer -Name $p -ErrorAction Stop).PortName } catch {}
if([string]::IsNullOrEmpty($port)){try {$port=(Get-CimInstance Win32_Printer | Where-Object {$_.Name -eq $p} | Select-Object -First 1).PortName}catch{}}
$bytes=New-Object byte[] ($env:QUALITY_DM.Length/2)
for($i=0;$i -lt $bytes.Length;$i++){$bytes[$i]=[Convert]::ToByte($env:QUALITY_DM.Substring($i*2,2),16)}
$ptr=[Runtime.InteropServices.Marshal]::AllocHGlobal($bytes.Length)
try {
[Runtime.InteropServices.Marshal]::Copy($bytes,0,$ptr,$bytes.Length)
if([string]::IsNullOrEmpty($env:QUALITY_KEY)) {
 foreach($g in @(@('source',6,12,2,24,88),@('media',35,34,4,64,196))) {
  $n=[QPrint]::DeviceCapabilities($p,$port,$g[1],[IntPtr]::Zero,$ptr)
  $m=[QPrint]::DeviceCapabilities($p,$port,$g[2],[IntPtr]::Zero,$ptr)
  if($n -le 0 -or $n -gt 1024 -or $n -ne $m){continue}
  $ids=[Runtime.InteropServices.Marshal]::AllocHGlobal($n*$g[3])
  $names=[Runtime.InteropServices.Marshal]::AllocHGlobal($n*$g[4]*2)
  try {
   if([QPrint]::DeviceCapabilities($p,$port,$g[1],$ids,$ptr) -ne $n){continue}
   if([QPrint]::DeviceCapabilities($p,$port,$g[2],$names,$ptr) -ne $n){continue}
   $current=if($g[0] -eq 'source'){[BitConverter]::ToUInt16($bytes,88)}elseif($bytes.Length -ge 200){[BitConverter]::ToUInt32($bytes,196)}else{0}
   for($j=0;$j -lt $n;$j++){
    $id=if($g[3] -eq 2){[Runtime.InteropServices.Marshal]::ReadInt16($ids,$j*2) -band 65535}else{[Runtime.InteropServices.Marshal]::ReadInt32($ids,$j*4)}
    $name=[Runtime.InteropServices.Marshal]::PtrToStringUni([IntPtr]::Add($names,$j*$g[4]*2),$g[4]).Split([char]0)[0].Trim()
    if($name){Write-Output "$($g[0])|$id|$current|$name"}
   }
  }finally{[Runtime.InteropServices.Marshal]::FreeHGlobal($ids);[Runtime.InteropServices.Marshal]::FreeHGlobal($names)}
 }
 $flags=[BitConverter]::ToUInt32($bytes,72)
 if(($flags -band 1024) -ne 0){
  $current=[BitConverter]::ToInt16($bytes,90)
  foreach($v in @(@(-1,'Rascunho'),@(-2,'Baixo'),@(-3,'Normal'),@(-4,'Alto'))){Write-Output "quality|$($v[0])|$current|$($v[1])"}
 }
}else{
 $flags=[BitConverter]::ToUInt32($bytes,72)
 $v=[int]$env:QUALITY_VALUE
 switch($env:QUALITY_KEY){
 'gdi.source' {$at=88;$width=2;$flag=512}
 'gdi.media' {$at=196;$width=4;$flag=33554432}
 'gdi.quality' {$at=90;$width=2;$flag=1024}
 default {throw 'Invalid field'}
 }
 if($bytes.Length -lt ($at+$width) -or [BitConverter]::ToUInt16($bytes,68) -lt ($at+$width)){throw 'Driver does not support this field'}
 [Runtime.InteropServices.Marshal]::WriteInt32($ptr,72,($flags -bor $flag))
 if($width -eq 2){[Runtime.InteropServices.Marshal]::WriteInt16($ptr,$at,[int16]$v)}else{[Runtime.InteropServices.Marshal]::WriteInt32($ptr,$at,$v)}
 $handle=[IntPtr]::Zero
 if(![QPrint]::OpenPrinter($p,[ref]$handle,[IntPtr]::Zero)){throw 'OpenPrinter failed'}
 try{
 $size=[QPrint]::DocumentProperties([IntPtr]::Zero,$handle,$p,[IntPtr]::Zero,[IntPtr]::Zero,0)
 if($size -le 0 -or $size -gt 1048576){throw 'Invalid driver size'}
 $out=[Runtime.InteropServices.Marshal]::AllocHGlobal($size)
 try{
 if([QPrint]::DocumentProperties([IntPtr]::Zero,$handle,$p,$out,$ptr,10) -ne 1){throw 'Driver refused settings'}
 $actual=if($width -eq 2){[Runtime.InteropServices.Marshal]::ReadInt16($out,$at)}else{[Runtime.InteropServices.Marshal]::ReadInt32($out,$at)}
 if($actual -ne $v){throw 'Driver changed requested setting'}
 $data=New-Object byte[] $size
 [Runtime.InteropServices.Marshal]::Copy($out,$data,0,$size)
 Write-Output ([BitConverter]::ToString($data).Replace('-',''))
 }finally{[Runtime.InteropServices.Marshal]::FreeHGlobal($out)}
 }finally{[void][QPrint]::ClosePrinter($handle)}
}
}finally{[Runtime.InteropServices.Marshal]::FreeHGlobal($ptr)}
"#;
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let mut child = std::process::Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script])
        .env("QUALITY_PRINTER",printer).env("QUALITY_DM",hex).env("QUALITY_KEY",key).env("QUALITY_VALUE",value)
        .stdout(Stdio::piped()).stderr(Stdio::piped())
        .creation_flags(0x08000000).spawn().map_err(spool_error)?;
    let mut stdout = child.stdout.take().ok_or_else(|| spool_error("stdout indisponível"))?;
    let mut stderr = child.stderr.take().ok_or_else(|| spool_error("stderr indisponível"))?;
    let output = std::thread::spawn(move || { let mut b = Vec::new(); stdout.read_to_end(&mut b).map(|_| b) });
    let errors = std::thread::spawn(move || { let mut b = Vec::new(); stderr.read_to_end(&mut b).map(|_| b) });
    let deadline = Instant::now() + Duration::from_secs(12);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(spool_error)? { break status; }
        if Instant::now() >= deadline {
            let _ = child.kill(); let _ = child.wait();
            return Err(spool_error("Tempo limite na consulta ao driver"));
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let out = output.join().map_err(|_| spool_error("Falha na leitura do driver"))?.map_err(spool_error)?;
    let err = errors.join().map_err(|_| spool_error("Falha na leitura do driver"))?.map_err(spool_error)?;
    if !status.success() { return Err(spool_error(String::from_utf8_lossy(&err))); }
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}
fn quality_gdi_options(printer: &str, previous: Option<&crate::DriverSettings>) -> Vec<crate::PrinterOption> {
    let Ok(raw) = quality_gdi_call(printer, previous, "", "") else { return Vec::new(); };
    let mut result = Vec::<crate::PrinterOption>::new();
    for line in raw.lines() {
        let parts: Vec<_> = line.splitn(4,'|').collect();
        if parts.len()!=4 { continue; }
        let label = match parts[0] { "source"=>"Origem do papel", "media"=>"Tipo de papel", "quality"=>"Qualidade", _=>continue };
        let i = if let Some(i)=result.iter().position(|o|o.group==parts[0]) {i} else {
            result.push(crate::PrinterOption{key:format!("gdi.{}",parts[0]),label:label.into(),group:parts[0].into(),choices:Vec::new(),default:parts[2].into()});
            result.len()-1
        };
        result[i].choices.push((parts[1].into(),parts[3].into()));
    }
    for o in &mut result {
        if !o.choices.iter().any(|(id,_)|id==&o.default) { o.choices.insert(0,(o.default.clone(),"Configuração atual do driver".into())); }
    }
    result
}
fn quality_gdi_apply(printer: &str, previous: Option<&crate::DriverSettings>, key: &str, value: &str) -> Result<crate::DriverSettings, Error> {
    let raw=quality_gdi_call(printer,previous,key,value)?;
    if raw.len()%2!=0 || !raw.is_ascii() { return Err(spool_error("Resposta inválida do driver")); }
    let bytes=(0..raw.len()).step_by(2).map(|i|u8::from_str_radix(&raw[i..i+2],16)).collect::<Result<Vec<_>,_>>().map_err(spool_error)?;
    let whole=crate::whole_dev_mode(bytes).ok_or_else(||spool_error("DEVMODE inválido"))?;
    Ok(crate::DriverSettings::new(printer,rgb::DevMode::from_bytes(whole).map_err(spool_error)?))
}

'''
p.write_text(s,encoding="utf-8")
p=p.parent/"ui"/"dialog.rs"
s=p.read_text(encoding="utf-8")
old="        let shown = form.show(ui, |ui, form, values| {"
new="""        let shown = form.show(ui, |ui, form, values| {
            if document {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                ui.spacing_mut().interact_size.y = 24.0;
                ui.spacing_mut().button_padding.y = 2.0;
            }"""
if old not in s: raise SystemExit("Print layout changed")
p.write_text(s.replace(old,new),encoding="utf-8")
