"""Generate digital stress cases with ReportLab and Pillow."""
from reportlab.pdfgen.canvas import Canvas
from reportlab.lib.utils import ImageReader
from PIL import Image, ImageDraw
from pathlib import Path
import sys
root=Path(sys.argv[1] if len(sys.argv)>1 else '/tmp/pdfcases')
root.mkdir(exist_ok=True)
im=Image.new('RGB',(130,80),'#054f4b')
d=ImageDraw.Draw(im)
d.ellipse((5,5,65,65),fill='#fede84')
d.text((68,30),'Z-951',fill='white')
pic=ImageReader(im)
def line(y,xs,items,size=10):
    c.setFont('Helvetica-Bold' if size>10 else 'Helvetica',size)
    for x,t in zip(xs,items): c.drawString(x,H-y,str(t))
def title(t): line(40,[30],[t],18)
def grid(x,y,width,rows,cols):
    c.setStrokeColorRGB(.55,.65,.62)
    for i in range(rows+1): c.line(x,H-y-i*30,x+width,H-y-i*30)
    for i in cols+[width]: c.line(x+i,H-y,x+i,H-y-30*rows)
H=610
c=Canvas(str(root/'Suppliers.pdf'),pagesize=(900,H))
for p in range(4):
    if p==1:
        title('Plate I - pump assembly')
        c.drawImage(pic,70,65,760,455)
        c.showPage()
        continue
    title(['Atlas / stock','','Atlas / stock continued','Delta / new inventory'][p])
    line(69,[30],['Delivery to central stores. Prices in EUR per piece.' if p!=2 else 'Continued from page 1. Prices on this page in EUR per dozen.'])
    xs=[30,105,190,460]
    grid(25,90,520,15,[0,75,160,430])
    line(110,xs,['SKU','Photo','Description','Price'] if p!=2 else ['SKU','Photo','Price','Description'],11)
    for i in range(14):
        y=140+i*30
        sku=f'{p}-{i:02}'
        desc='Control valve '+str(i)
        if p==0 and i==13:desc='High pressure pump with'
        if p==2 and not i:sku='';desc='ceramic seals'
        else:c.drawImage(pic,106,H-y-5,36,22)
        line(y,xs,[sku,'',desc,50+i] if p!=2 else [sku,'','' if not i else 50+i,desc])
    if p==0:
        line(110,[590,720,810],['Depot','Open','Closed'],11)
        for i in range(9):line(140+i*30,[590,720,810],['Zone '+str(i),i+11,2])
    else:
        line(120,[580],['Notes on manufacturing'],12)
        line(144,[580],['All components require inspection before dispatch.'])
    line(586,[30,815],['Restricted distribution',p+1])
    c.showPage()
c.save()
H=840
c=Canvas(str(root/'Ledger.pdf'),pagesize=(740,H))
for p in range(12):
    title(f'Branch {p//3+1} - independent audit / sheet {p%3+1} of 3')
    line(64,[30],['New branch. Start a separate register.' if p%3==0 else 'Register continued from previous sheet.'])
    xs=[30+83*j for j in range(8)]
    line(95,xs,'Ref East West North South Tax Net Status'.split(),11)
    for i in range(43):
        line(114+i*15,xs,[f'R{p*43+i:04}']+[i*j+p for j in range(1,7)]+['Due' if i%3 else 'Paid'])
    line(784,[30],['* Net excludes local adjustments.'])
    line(815,[30,660],['Finance / Confidential',p+1])
    c.showPage()
c.save()
c=Canvas(str(root/'ImageOnly.pdf'),pagesize=(130,80))
c.drawImage(pic,0,0,130,80)
c.showPage()
c.save()
# A single 18-page schedule crosses the 16-page review boundary.
H=820
c=Canvas(str(root/'Schedule.pdf'),pagesize=(760,H))
for p in range(18):
    title(f'Schedule C / North Basin equipment, part {p+1} of 18')
    line(65,[30],['Single continuous register. Quantities are in crates. A blank code continues the previous description.'])
    line(95,[350,550],['Installed','Reserved'],12)
    xs=[30,140,350,440,550,650]
    line(115,xs,['Code','Equipment','Indoor','Outdoor','Indoor','Outdoor'],11)
    y=139
    for i in range(32):
        k=p*32+i
        line(y,xs,[f'N{k:04}',f'Valve kit {k}',k,k+1,k+2,k+3])
        y+=18
        if i==30 and p in (0,15,16):
            line(y,[140],['with stainless fittings'])
            y+=16
    line(770,[30],['Quantities exclude assets under repair.'])
    line(799,[30,660],['North Basin  /  equipment schedule',p+1])
    c.showPage()
c.save()
