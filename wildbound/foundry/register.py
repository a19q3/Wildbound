"""Six short keeper coats and the four keepsakes that fit in a pocket."""
from pathlib import Path
from struct import pack
import sys
from arch import chunk

ROOT = Path(__file__).resolve().parents[2] / "assets/voxygen/voxel/keeper"
# Dark tunic, lit seam, lining, clasp and binding.
CLOTH = {
    'orun':   ('214457','357184','ee652c','ffc266','a53924'),
    'pelagos':('243960','396ca8','f6f0d6','6ccdda','3187ba'),
    'mordane':('362c37','5a4240','b14a28','ffb44e','713c33'),
    'nivora': ('345473','4a80ab','e9f1e8','c98f4d','95bfce'),
    'thess':  ('204340','306a53','8db753','f4d987','4e9238'),
    'avarn':  ('473955','7b596d','d2a65a','fff1d0','946742'),
}


def bake(name, size, cells, colors):
    palette = bytearray(1024)
    # The humanoid material slots occupy the start of the palette.
    for i, color in enumerate(colors, 32):
        palette[4*i:4*i+4] = bytes.fromhex(color+'ff')
    voxels = bytearray()
    for point, color in sorted(cells.items()):
        assert all(0 <= p < n for p,n in zip(point,size))
        voxels.extend((*point, color+33))
    data = (chunk(b'SIZE', pack('<III', *size)) +
            chunk(b'XYZI', pack('<I',len(cells))+voxels) +
            chunk(b'RGBA',palette))
    blob = b'VOX '+pack('<I',150)+chunk(b'MAIN',b'',data)
    path = ROOT/(name+'.vox')
    if '--check' in sys.argv:
        if blob != path.read_bytes():
            sys.exit('Rebake '+name)
    else:
        path.write_bytes(blob)


def coat(name, palette):
    c = {}
    # Shoulder plane at z=4. Keep the arm hinges and the head socket clear.
    for z,w in enumerate([4,5,6,7,6,4]):
        for y in range(-3,4):
            width = w-max(0,abs(y)-1)
            for x in range(7-width,7+width):
                edge = min(x-7+width,6+width-x)
                shade = 0 if z==0 or edge==0 else 1
                if y>0 and x in (6,7):
                    shade = 0 if x==6 else 4
                if z==4 and x in (3,10):
                    shade = 3
                c[x,y+5,z] = shade
    for x in range(4,10):
        for y in range(3,8):
            if y in (3,7) or x in (4,9):
                c[x,y,5] = 2
                if name in ('nivora','orun','mordane'):
                    c[x,y,6] = 4 if name=='mordane' else 2
    if name=='orun':
        for x in range(2,12):
            for z in (3,4,5):
                c[x,1,z] = 3 if x in (3,10) else (5 if z==3 else 6)
        for z in range(1,6):
            c[3,0,z] = 4
            c[4,0,z] = 2
        c[7,9,5] = 2
        c[8,9,4] = 3
    elif name in ('pelagos','thess'):
        for z in range(0,6):
            for x in range(2,12):
                if name=='thess' and 5<=x<=8 and z<3:
                    continue
                c[x,1,z] = 2 if z in (0,4) else 4 if x%3 else 1
        for z in range(3,7):
            c[3+(z//2),8,z] = 3 if z%2 else 2
    elif name=='mordane':
        for z in range(6):
            for y in (1,8):
                c[z+4,y,z] = 3 if z==3 else 2
                c[z+5,y,z] = 4
        for x in (1,2,3):
            c[x,4,5]=3
            c[x,5,5]=2
    elif name=='nivora':
        for x in range(2,12):
            for y in (2,3,7,8):
                c[x,y,5] = 2 if x%3 else 4
        for z in (1,3,5):
            for x in range(5,9):
                c[x,9,z]=3 if x%3 else 0
    else:
        for z in range(5):
            for y in (1,9):
                for x in (5,8):
                    c[x,y,z] = 3 if z==2 else 2
                c[7,y,z] = 3 if z%2 else 4
        for x in range(3,11):
            c[x,2,0]=2
    bake(name,(14,10,9),c,(*palette,'b69064','ddc692'))


POCKET = {
    'book': ['.gggggge','gccccccg','gcggggcg','gcgllgcg','gcggggcg','gccccccg','gccccccg','.eeeeee.'],
    'compass':['...gg...','..gggg..','.geereg.','gelerleg','gelelleg','.gelleg.','..gggg..','........'],
    'seed': ['..g..g..','.gggggg.','..cccc..','.cceegc.','cceegggc','ccceggcc','ccllggcc','.cccccc.'],
    'whistle':['.......g','...ggggg','..gllgg.','.gceccg.','ggglllg.','gggggg..','gc......','........'],
}


if __name__ == '__main__':
    if '--check' not in sys.argv:
        ROOT.mkdir(exist_ok=True)
    for name,palette in CLOTH.items():
        coat(name,palette)
    for name,rows in POCKET.items():
        cells = {}
        for z,row in enumerate(reversed(rows)):
            for x,pixel in enumerate(row):
                if pixel!='.':
                    for y in range(3):
                        cells[x,y,z]='gcelr'.index(pixel)
        bake(name,(8,3,8),cells,('da9d49','925039','ffebbf','225563','ca3d32'))
