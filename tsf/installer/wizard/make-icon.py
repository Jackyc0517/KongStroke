"""Render the original KongStroke pictogram; source requires Pillow."""
from pathlib import Path
import sys
from PIL import Image, ImageDraw


def render(size: int) -> Image.Image:
    # The marks are original vector strokes, not extracted from a system font.
    side = 512
    image = Image.new('RGBA', (side, side))
    mask = Image.new('L', image.size)
    ImageDraw.Draw(mask).rounded_rectangle((29, 29, 482, 482), radius=111, fill=255)
    tile = Image.new('RGBA', image.size)
    pixels = tile.load()
    for y in range(side):
        for x in range(side):
            f = min(1.0, max(0.0, (x + y) / (side * 1.55) - 0.12))
            pixels[x, y] = tuple(round(a + (b-a)*f) for a,b in zip((39, 125, 234), (19, 47, 125))) + (255,)
    image.paste(tile, (0,0), mask)
    draw=ImageDraw.Draw(image)
    draw.rounded_rectangle((31, 31, 480, 480), radius=110, outline=(111,167,249,255),width=3)
    def stroke(points, color, width):
        draw.line(points,fill=color,width=width,joint='curve')
        a=width//2
        for x,y in (points[0],points[-1]):
            draw.ellipse((x-a,y-a,x+a,y+a),fill=color)
    white=(247,250,255,255)
    stroke([(127,172),(377,172)],white,42)     # 橫
    stroke([(241,112),(241,318),(211,361)],white,42)  # 折筆
    stroke([(323,252),(372,310)],(155,230,255,255),42)  # 點
    stroke([(126,400),(373,400)],(73,176,247,255),25)   # 海港水平線
    return image.resize((size,size), Image.Resampling.LANCZOS)


if __name__ == '__main__':
    dest=Path(sys.argv[1]); dest.mkdir(parents=True, exist_ok=True)
    img=render(256)
    img.save(dest/'KongStroke.png')
    img.save(dest/'KongStroke.ico',sizes=[(n,n) for n in (16,20,24,32,40,48,64,96,128,256)],bitmap_format='bmp')
