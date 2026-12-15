"""Build a tiny, original mixed-orientation six-page PDF for the print pipeline."""
from pathlib import Path
def emit(objects):
    content = bytearray(b"%PDF-1.4\n")
    offsets = []
    for n, obj in enumerate(objects, 1):
        offsets.append(len(content))
        content.extend(f"{n} 0 obj\n{obj}\nendobj\n".encode("ascii"))
    start = len(content)
    content.extend(f"xref\n0 {len(objects)+1}\n0000000000 65535 f \n".encode("ascii"))
    for pos in offsets:
        content.extend(f"{pos:010d} 00000 n \n".encode("ascii"))
    content.extend(f"trailer\n<< /Size {len(objects)+1} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n".encode("ascii"))
    return content
objects = ["<< /Type /Catalog /Pages 2 0 R >>","<< /Type /Pages /Count 6 /Kids [3 0 R 5 0 R 7 0 R 9 0 R 11 0 R 13 0 R] >>"]
for i in range(6):
    w,h = (120,160) if i%2==0 else (160,120)
    color = "0 0 1" if i%2==0 else "1 0 0"
    b = f"{color} rg 0 0 {w} {h} re f\n"
    objects.extend([f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << >> /Contents {4+2*i} 0 R >>",f"<< /Length {len(b)} >>\nstream\n{b}endstream"])
Path("prova.pdf").write_bytes(emit(objects))
