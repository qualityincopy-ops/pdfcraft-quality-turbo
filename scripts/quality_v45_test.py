"""Exercise the very same Windows native renderer, optionally with virtual PrintDocument."""
import os
from pathlib import Path
import struct
import subprocess
import tempfile

def fixture():
    objects = [b"<< /Type /Catalog /Pages 2 0 R >>",
               b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>"]
    for index, color in enumerate((b"0 0 0", b"0.3 0.3 0.3")):
        objects.append(f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> /Contents {4+index*2} 0 R >>".encode())
        content = b"0 0 0 rg 100 100 400 600 re f" if index==0 else b"0 0 0 rg 100 100 100 600 re f"
        objects.append(b"<< /Length %d >>\nstream\n"%len(content)+content+b"\nendstream")
    out = bytearray(b"%PDF-1.4\n")
    offsets = [0]
    for i, obj in enumerate(objects,1):
        offsets.append(len(out))
        out += f"{i} 0 obj\n".encode()+obj+b"\nendobj\n"
    xref = len(out)
    out += f"xref\n0 {len(offsets)}\n0000000000 65535 f \n".encode()
    for offset in offsets[1:]:
        out += f"{offset:010d} 00000 n \n".encode()
    out += f"trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return out

script=Path("crates/print/src/spool/quality_native_558e_v45.ps1").read_text()
# In-process render verification, not a mocked raster.
marker="[QNativePrint]::Print($first,$env:Q42_QUEUE"
pos=script.index(marker)
end=script.index("\n} catch",pos)
probe="""$a=Render-Page $doc 0 300
 $b=Render-Page $doc 1 300
 try {
  if($doc.PageCount -ne 2 -or $a.Width -lt 2450 -or $a.Height -lt 3450 -or $a.Width -gt 2500 -or $a.Height -gt 3550){throw 'Bad native dimensions'}
  $c=$a.GetPixel([int]($a.Width/2),[int]($a.Height/2))
  $d=$b.GetPixel([int]($b.Width/2),[int]($b.Height/2))
  $left=$b.GetPixel([int]($b.Width/4),[int]($b.Height/2))
  if($c.R -gt 10 -or $d.R -lt 245 -or $left.R -gt 10){throw 'Blank or indistinguishable native pages'}
  [Console]::WriteLine('V45 two different 300dpi pages OK')
 } finally {$a.Dispose();$b.Dispose()}"""
def run(s, env, data=None, pages=()):
    with tempfile.TemporaryDirectory() as d:
        root=Path(d)
        (root/"engine.ps1").write_text(s,encoding="utf-8")
        (root/"document.pdf").write_bytes(fixture() if data is None else data)
        (root/"pages.bin").write_bytes(struct.pack("<I",len(pages))+b"".join(struct.pack("<I",page) for page in pages))
        p=subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-STA","-Command",
            "& ([scriptblock]::Create([IO.File]::ReadAllText([IO.Path]::Combine($env:Q45_JOB_DIR,'engine.ps1'))))"],
            env=dict(env,Q45_JOB_DIR=d),capture_output=True, timeout=180)
        print(p.stdout.decode(errors="replace"))
        if p.returncode: raise RuntimeError(p.stderr.decode(errors="replace"))
        return p.stdout
env=os.environ.copy()
env.update(Q43_PAPER_W="827",Q43_PAPER_H="1169",Q43_ORIENTATION="auto")
assert b"V45 two different" in run(script[:pos]+probe+script[end:],env)
# A hosted runner may not include Microsoft Print to PDF. Do not modify its printer service.
queues=subprocess.check_output(["powershell.exe","-NoProfile","-Command",
    "Add-Type -AssemblyName System.Drawing; [System.Drawing.Printing.PrinterSettings]::InstalledPrinters"],text=True)
if "Microsoft Print to PDF" in queues:
    with tempfile.TemporaryDirectory() as d:
        output=str(Path(d)/"native.pdf")
        env.update(Q42_QUEUE="Microsoft Print to PDF",Q42_TITLE="V45 native test",Q42_COPIES="1",Q42_COLLATE="0",Q42_DUPLEX="off",Q42_TEST_OUTPUT=output)
        out=run(script,env,pages=(1,0))
        assert b"DONE 2" in out and b"START V45 BAT_UNICO 2" in out
        assert b"PAGE 1 2" in out and b"PAGE 2 2" in out
        single=str(Path(d)/"single.pdf")
        # One-page selection uses the same script and must also produce ink.
        single_env=dict(env,Q42_TEST_OUTPUT=single)
        one=run(script,single_env,pages=(0,))
        assert b"START V45 BAT_UNICO 1" in one and b"DONE 1" in one
        assert Path(single).stat().st_size>1000
        single_probe="""$a=Render-Page $doc 0 300
 try {
  if($doc.PageCount -ne 1 -or $a.GetPixel([int]($a.Width/2),[int]($a.Height/2)).R -gt 20){throw 'Blank single-page output'}
  [Console]::WriteLine('V45 one-page virtual output OK')
 } finally {$a.Dispose()}"""
        assert b"V45 one-page virtual output OK" in run(script[:pos]+single_probe+script[end:],env,data=Path(single).read_bytes())
        assert Path(output).stat().st_size>1000
        # Verify the output of the virtual driver itself, not only the input bitmap.
        # The reverse selection must survive as grey then black, neither blank.
        probe_output=probe.replace("$left=$b.GetPixel([int]($b.Width/4),[int]($b.Height/2))","$left=$a.GetPixel([int]($a.Width/4),[int]($a.Height/2))").replace("$c.R -gt 10 -or $d.R -lt 245 -or $left.R -gt 10","$c.R -lt 245 -or $d.R -gt 10 -or $left.R -gt 10").replace("V45 two different 300dpi pages OK","V45 virtual output page order and ink OK")
        print(run(script[:pos]+probe_output+script[end:],env,data=Path(output).read_bytes()))
else:
    print("Virtual printer unavailable: physical spool test not performed by CI.")
