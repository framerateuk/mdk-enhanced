"""Draws the program's icon (own artwork, nothing of the game): launcher/icon.png and icon.ico. Needs Pillow."""
import os
from PIL import Image, ImageDraw
os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
S = 4
im = Image.new("RGBA", (256 * S, 256 * S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
b = lambda *v: [x * S for x in v]
d.rounded_rectangle(b(8, 8, 248, 248), 36 * S, fill=(44, 18, 14))
# a lens over an orange sky, with a sight in it
d.ellipse(b(34, 34, 222, 222), fill=(18, 16, 20))
sky = Image.new("RGBA", im.size)
s = ImageDraw.Draw(sky)
for y in range(256):
    t = y / 255
    s.rectangle(b(0, y, 256, y + 1), fill=(int(120 + 130 * t), int(26 + 130 * t * t), int(20 + 24 * t), 255))
s.polygon(b(0, 256, 0, 176, 60, 150, 96, 168, 128, 140, 170, 172, 206, 152, 256, 178, 256, 256), fill=(58, 20, 18, 255))
lens = Image.new("L", im.size, 0)
ImageDraw.Draw(lens).ellipse(b(48, 48, 208, 208), fill=255)
im.paste(sky, (0, 0), lens)
G = (120, 240, 110)
d.ellipse(b(100, 100, 156, 156), outline=G, width=6 * S)
for line in ((128, 62, 128, 114), (128, 142, 128, 194), (62, 128, 114, 128), (142, 128, 194, 128)):
    d.line(b(*line), fill=G, width=6 * S)
d.ellipse(b(123, 123, 133, 133), fill=G)
im = im.resize((256, 256), Image.LANCZOS)
im.save("launcher/icon.png")
im.save("launcher/icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
