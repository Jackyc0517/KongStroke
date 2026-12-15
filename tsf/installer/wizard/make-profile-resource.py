"""Convert a multiframe Windows ICO to one PE icon group (RT_GROUP_ICON ID 1)."""
import struct
import sys
from pathlib import Path


def assembly(ico):
    reserved, kind, count = struct.unpack_from('<HHH', ico)
    assert reserved == 0 and kind == 1 and 0 < count < 64
    images = []
    group = bytearray(ico[:6])
    for i in range(count):
        entry = 6 + i * 16
        size, offset = struct.unpack_from('<II', ico, entry + 8)
        assert size and offset >= 6 + count * 16 and offset + size <= len(ico)
        images.append(ico[offset:offset+size])
        group += ico[entry:entry+12] + struct.pack('<H', i+1)

    out = ['.section .rsrc$01,"dr"', 'root:', '.long 0, 0, 0', '.short 0, 2',
           '.long 3, (icons-root) | 0x80000000', '.long 14, (groups-root) | 0x80000000',
           'icons:', '.long 0, 0, 0', f'.short 0, {count}']
    for i in range(count):
        out.append(f'.long {i+1}, (lang{i}-root) | 0x80000000')
    out += ['groups:', '.long 0, 0, 0', '.short 0, 1', f'.long 1, (lang{count}-root) | 0x80000000']
    for i in range(count+1):
        out += [f'lang{i}:', '.long 0, 0, 0', '.short 0, 1', f'.long 0, data{i}-root']
    blobs = [*images, bytes(group)]
    for i, blob in enumerate(blobs):
        out += [f'data{i}:', f'.rva bytes{i}', f'.long {len(blob)}, 0, 0']
    out += ['.section .rsrc$02,"dr"']
    for i, blob in enumerate(blobs):
        out += ['.p2align 2', f'bytes{i}:']
        for n in range(0,len(blob),32):
            out.append('.byte ' + ','.join(map(str, blob[n:n+32])))
    return '\n'.join(out) + '\n'


if __name__ == '__main__':
    if len(sys.argv) != 3:
        raise SystemExit('usage: make-profile-resource.py BRAND.ico OUTPUT.s')
    Path(sys.argv[2]).write_text(assembly(Path(sys.argv[1]).read_bytes()), encoding='ascii')
