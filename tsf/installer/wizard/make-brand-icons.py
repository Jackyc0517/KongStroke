"""Build KongStroke v2 icons locally from the two supplied transparent tiles."""
import argparse
from pathlib import Path
import struct

from PIL import Image, ImageDraw, ImageFont

SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)


def tile(path):
    rgba = Image.open(path).convert('RGBA')
    alpha = rgba.getchannel('A')
    box = alpha.point(lambda n: 255 if n >= 128 else 0).getbbox()
    if not box or box[2]-box[0] != box[3]-box[1]:
        raise ValueError('Expected a square icon on a transparent canvas')
    # Trim the photo residue outside the tile, while retaining its own highlights.
    rgba.putalpha(alpha.point(lambda n: 0 if n < 64 else n))
    return rgba.crop(box)


def glyph(font_path, character='筆'):
    canvas = Image.new('RGBA', (512, 512))
    mask = Image.new('L', canvas.size)
    weight = ImageFont.truetype(font_path, 445)
    draw = ImageDraw.Draw(mask)
    x0, y0, x1, y1 = draw.textbbox((0, 0), character, font=weight, stroke_width=7)
    position = ((512-x1-x0)//2, (512-y1-y0)//2)
    draw.text(position, character, font=weight, stroke_width=7, fill=255)
    # A narrow dark keyline makes the stand-alone white glyph work on either taskbar.
    outline = Image.new('L', canvas.size)
    ImageDraw.Draw(outline).text(position, character, font=weight, stroke_width=19, fill=255)
    canvas.paste((24, 35, 50, 255), mask=outline)
    canvas.paste((250, 251, 255, 255), mask=mask)
    return canvas


def write_icon(source, path, sizes):
    source.resize((256, 256), Image.Resampling.LANCZOS).save(path, sizes=[(n,n) for n in sizes], bitmap_format='bmp')
    result = Image.open(path)
    assert result.ico.sizes() == {(n,n) for n in sizes}
    for n in sizes:
        a = result.ico.getimage((n,n)).getchannel('A')
        assert a.getextrema() == (0, 255)
    data = path.read_bytes()
    for i in range(len(sizes)):
        entry = struct.unpack_from('<BBBBHHII', data, 6+16*i)
        assert entry[5] == 32 and entry[6] > 40 and entry[7] + entry[6] <= len(data)


def preview(marks, font_path, output):
    board = Image.new('RGB',(744,368),'#eef0f5')
    draw = ImageDraw.Draw(board)
    title=ImageFont.truetype(font_path,26)
    label=ImageFont.truetype(font_path,16)
    draw.text((28,20),'港筆｜圖示樣式',font=title,fill='#162435')
    for i,(mark,name) in enumerate(zip(marks,('深藍鍵帽 · 主圖示','淺色鍵帽','單字「筆」'))):
        x=28+i*234
        draw.rounded_rectangle((x,72,x+220,336),18,fill='white')
        draw.text((x+110,287),name,anchor='mt',font=label,fill='#162435')
        large=mark.resize((136,136),Image.Resampling.LANCZOS)
        board.paste(large,(x+42,90),large)
        for j,color in enumerate(('#192334','#e9eef4')):
            px=x+55+60*j
            draw.rounded_rectangle((px,243,px+50,275),7,fill=color)
            tiny=mark.resize((16,16),Image.Resampling.LANCZOS)
            board.paste(tiny,(px+17,251),tiny)
    board.save(output)


if __name__ == '__main__':
    p=argparse.ArgumentParser()
    p.add_argument('--mode-glyphs',action='store_true',help='Generate only the fixed 中 and 英 mode glyphs')
    p.add_argument('dark',type=Path,nargs='?',help='Historic dark keycap; omit both keycaps for the current single-glyph brand')
    p.add_argument('light',type=Path,nargs='?')
    for arg in ('font','output'):
        p.add_argument(arg,type=Path)
    args=p.parse_args()
    if bool(args.dark)!=bool(args.light):
        p.error('Provide both historical keycaps or neither')
    if args.mode_glyphs and args.dark:
        p.error('Mode glyphs do not use keycap art')
    args.output.mkdir(parents=True,exist_ok=False)
    letter=glyph(args.font)
    if args.mode_glyphs:
        write_icon(glyph(args.font,'中'),args.output/'Chinese.ico',SIZES[:6])
        write_icon(glyph(args.font,'英'),args.output/'English.ico',SIZES[:6])
        raise SystemExit(0)
    marks=(('KongStroke',letter,SIZES),)
    if args.dark:
        dark,light=tile(args.dark),tile(args.light)
        marks=(('KongStroke',dark,SIZES),('KongStrokeLight',light,SIZES[:4]),('KongStrokeGlyph',letter,SIZES[:4]))
        preview((dark,light,letter),args.font,args.output/'KongStroke-Icon-Choices.png')
    for stem,img,sizes in marks:
        write_icon(img,args.output/(stem+'.ico'),sizes)
    marks[0][1].resize((256,256),Image.Resampling.LANCZOS).save(args.output/'KongStroke.png')
