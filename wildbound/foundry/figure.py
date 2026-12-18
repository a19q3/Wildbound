"""Pack a sequence of rigid voxel bones in figure-local metres."""
from struct import pack
from arch import chunk


def encode(grid, paint, colors, count, *, palette_start=22):
    # DotVox maps the byte to a zero-based palette slot. Voxygen reserves
    # 16 for hollow cells and 17..21 for material substitutions.
    assert 0 <= palette_start and palette_start + len(colors) <= 255
    paint_ids = {key: i+palette_start for i,key in enumerate(colors)}
    palette = bytearray(1024)
    for key,i in paint_ids.items():
        palette[i*4:i*4+4] = bytes.fromhex(colors[key]+"ff")
    parts = [{} for _ in range(count)]
    for x in range(grid):
        for y in range(grid):
            for z in range(grid):
                for bone,c in paint((2*x+1)/grid-1,(2*y+1)/grid-1,(2*z+1)/grid):
                    parts[bone][x,y,z]=paint_ids[c]+1
    data = chunk(b"PACK", pack("<I",len(parts)))
    for part in parts:
        assert part
        cells=b"".join(bytes((*p,c)) for p,c in part.items())
        data+=chunk(b"SIZE",pack("<III",grid,grid,grid))
        data+=chunk(b"XYZI",pack("<I",len(part))+cells)
    data+=chunk(b"RGBA",palette)
    return b"VOX "+pack("<I",150)+chunk(b"MAIN",b"",data)
