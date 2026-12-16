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

# Original stress document: an embedded Type 3 glyph drawn from rectangles,
# a translucent overlay and a shared 2600x3500 RGB test raster. No client files.
import zlib
def stream(header,data):
    return f"<< {header} /Length {len(data)} >>\nstream\n{data}\nendstream"
objects=["<< /Type /Catalog /Pages 2 0 R >>","",
         "<< /Type /ExtGState /ca 0.5 /CA 0.5 >>",
         "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 500 700] /FontMatrix [0.001 0 0 0.001 0 0] /Encoding << /Type /Encoding /Differences [65 /Mark] >> /FirstChar 65 /LastChar 65 /Widths [550] /Resources << >> /CharProcs << /Mark 5 0 R >> >>",
         stream("","550 0 d0 0 0 500 700 re f")]
raw=(bytes((40,170,80))*2600)*3500
objects.append(stream("/Type /XObject /Subtype /Image /Width 2600 /Height 3500 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter [/ASCIIHexDecode /FlateDecode]",zlib.compress(raw).hex()+">"))
kids=[]
for i in range(113):
    k=len(objects)+1
    kids.append(f"{k} 0 R")
    width,height=(2380,3368) if i==112 else (595,842)
    content="0 0 1 rg 0 0 595 842 re f "
    if i%4==0:content+="q /Half gs 1 0 0 rg 0 0 595 842 re f Q"
    if i%4==1:content+="q 595 0 0 842 0 0 cm /Img Do Q"
    if i%4==2:content+="1 1 1 rg BT /Mark 120 Tf 270 380 Td (A) Tj ET"
    if i%4==3:content+="1 0 0 rg 0 0 595 842 re f"
    if i==112:content="0 0 1 rg 0 0 2380 3368 re f"
    objects.extend([f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /Font << /Mark 4 0 R >> /ExtGState << /Half 3 0 R >> /XObject << /Img 6 0 R >> >> /Contents {k+1} 0 R >>",stream("",content)])
objects[1]="<< /Type /Pages /Count 113 /Kids ["+" ".join(kids)+"] >>"
Path("mixed.pdf").write_bytes(emit(objects))
