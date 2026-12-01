from PIL import Image, ImageDraw
import math, random
from pathlib import Path
W,H=960,320
out=Path(__file__).parent/'crates/ui-egui/src/vice_art';out.mkdir(exist_ok=True)
configs=[('sunset',[(86,73,131),(176,107,157),(247,143,142),(255,201,126)],(65,39,80),(255,219,163)),('neon',[(22,22,66),(72,39,121),(162,48,135),(248,110,156)],(24,17,57),(255,155,202)),('coast',[(39,81,125),(73,155,173),(130,204,195),(255,205,154)],(19,62,78),(255,233,183))]
for name,colors,ink,sun in configs:
 im=Image.new('RGB',(W,H));d=ImageDraw.Draw(im)
 for y in range(H):
  t=y/(H-1)*3;i=min(2,int(t));f=t-i;d.line((0,y,W,y),fill=tuple(round(a+(b-a)*f) for a,b in zip(colors[i],colors[i+1])))
 # soft sun and distant horizon
 d.ellipse((690,128,784,222),fill=sun)
 rng=random.Random(40)
 for x in range(0,W,18):
  h=rng.randint(8,32);d.rectangle((x,270-h,x+14,273),fill=tuple(round(a*.48+b*.52) for a,b in zip(ink,colors[-1])))
 d.rectangle((0,273,W,H),fill=tuple(round(a*.68+b*.32) for a,b in zip(ink,colors[-1])))
 for y in range(280,320,7):
  for x in range(0,W,90):
   xx=x+rng.randint(0,45);d.line((xx,y,xx+rng.randint(10,50),y),fill=tuple(round(a*.45+b*.55) for a,b in zip(ink,colors[-1])),width=1)
 def palm(x,y,topx,topy,s):
  pts=[]
  for j in range(25):
   t=j/24;pts.append((x+(topx-x)*t*t,y+(topy-y)*t))
  for j in range(24):d.line([pts[j],pts[j+1]],fill=ink,width=max(2,int(s*(1-j/35))))
  for k in range(9):
   a=math.radians(190+k*20);L=s*(6.0+1.1*math.sin(k*2));dx,dy=math.cos(a),math.sin(a)
   # arch with tapered leaflets
   def p(t):return (topx+dx*L*t,topy+dy*L*t+L*.38*t*t)
   path=[p(j/22) for j in range(23)];d.line(path,fill=ink,width=max(2,int(s*.15)))
   for j in range(2,21):
    t=j/22;px,py=p(t);leaf=L*.24*math.sin(math.pi*t)**.6
    for sign in (-1,1):
     ex=px+dx*leaf*.55-dy*leaf*sign;ey=py+dy*leaf*.55+dx*leaf*sign+leaf*.45
     d.polygon([(px,py),(px-dx*s*.13,py-dy*s*.13),(ex,ey)],fill=ink)
  d.ellipse((topx-s*.3,topy-s*.2,topx+s*.3,topy+s*.3),fill=ink)
 palm(25,330,102,77,21);palm(935,330,864,43,25);palm(165,330,202,181,10);palm(820,330,783,224,7)
 im.convert('RGBA').tobytes();(out/(name+'.rgba')).write_bytes(im.convert('RGBA').tobytes())
 if name=='sunset': im.save('/mnt/data/PdfCraft_V9_Sunset_Fundo.png')
