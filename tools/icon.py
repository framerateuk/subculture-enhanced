"""Draws the program's icon (own artwork, nothing of the game): launcher/icon.png and icon.ico. Needs Pillow."""
import os
from PIL import Image, ImageDraw
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
S = 4
im = Image.new("RGBA", (256 * S, 256 * S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
b = lambda *v: [x * S for x in v]
d.rounded_rectangle(b(8, 8, 248, 248), 36 * S, fill=(13, 92, 112))
low = Image.new("RGBA", im.size, (0, 0, 0, 0))
ImageDraw.Draw(low).rounded_rectangle(b(8, 8, 248, 248), 36 * S, fill=(9, 66, 86))
im.paste(low.crop(b(0, 150, 256, 256)), b(0, 150)[:2], low.crop(b(0, 150, 256, 256)))
O, D, K, L = (245, 166, 35), (205, 122, 18), (22, 30, 38), (190, 236, 245)
d.polygon(b(62, 118, 30, 92, 30, 186, 62, 160), fill=D)              # tail fin
d.rounded_rectangle(b(20, 104, 30, 174), 5 * S, fill=K)               # propeller
d.rounded_rectangle(b(110, 66, 164, 110), 10 * S, fill=D)             # tower
d.line(b(130, 68, 130, 42, 152, 42), fill=K, width=9 * S)             # periscope
d.ellipse(b(46, 88, 226, 190), fill=O)
half = Image.new("L", im.size, 0); ImageDraw.Draw(half).ellipse(b(46, 88, 226, 190), fill=255)
half.paste(0, b(0, 0, 256, 148)); im.paste(D, (0, 0), half)
for x, r in ((186, 24), (134, 14), (96, 14)):
    d.ellipse(b(x - r, 132 - r, x + r, 132 + r), fill=K)
    d.ellipse(b(x - r + 6, 132 - r + 6, x + r - 6, 132 + r - 6), fill=L)
for x, y, r in ((206, 62, 11), (226, 38, 7), (190, 34, 5)):
    d.ellipse(b(x - r, y - r, x + r, y + r), outline=L, width=4 * S)
im = im.resize((256, 256), Image.LANCZOS)
im.save("launcher/icon.png")
im.save("launcher/icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
