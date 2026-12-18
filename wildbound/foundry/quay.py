"""Freeport. An open-sided harbour office, a signing desk and a brass mirror."""
from pathlib import Path
import sys
from figure import encode

PAINT = dict(ink='25213e', green='196565', wash='428c88', shadow='352b3d', edge='553748',
             oak='94553d', wood='b5764b', pine='d99a5c', light='edb969', blue='78bad2',
             gold='f5be58', bronze='b86832', brass='ffe5a1', rain='9ddddf', sea='3e8a99',
             paper='ace4e5', crease='6bacb6', plum='702e88', lilac='aa69cf', rope='cd9e6d',
             cream='ffedbf', red='c34035', moss='7db260', plant='3d8952', leaf='236648')


def room(x, y, z):
    # The floor fills a six-metre square. Its edge points down the slipway.
    x, y, z = (round((v+1)*24-.5) for v in (x,y,z))
    z -= 24
    i = abs(2*x-47)
    if z < 2:
        stain = (x*3+y//9)%7
        c = 'oak' if x%4==0 or (y+x//4*9)%23==0 else 'wood' if stain<5 else 'pine'
        if i < 16 and 12 < y < 34:
            c = 'green' if i in (1,15) else 'wash'
            if i==13 or y in (14,32):
                c = 'light' if (x+y)%3 else 'pine'
            if i < 7 and abs(y-24)<3:
                c = 'sea' if i+abs(y-24)<6 else 'green'
        # The floor darkens underneath the desk, storage crate and boot mat.
        if z==1 and (30<=x<=37 and 20<=y<=27 or 8<=x<=14 and 23<=y<=29):
            c='edge'
        if z==1 and (x-23.5)**2+2*(y-23.5)**2<13:
            c='green'
        yield 0,c
    if y in (39,40,41):
        if z in (2,3,7,8,25,26,27):
            yield 1,'gold' if z==7 else 'green' if z in (8,25) else 'edge'
        elif 3<z<7 or 27<z<35:
            yield 1,'oak' if x%3 else 'wood'
        elif 8<z<25 and i in (19,37,39):
            yield 1,'pine' if i==19 else 'green'
        elif z==22 or (z>21 and (x+z)%5==0):
            yield 1,'bronze'
    if 36<=y<=42 and i in (33,35,45,47) and 1<z<=34:
        yield 1,'bronze' if z in (6,9,21,24) else 'green' if y==36 else 'shadow'
    elif 35<=y<=41 and z in (7,8):
        yield 1,'pine' if z==8 else 'edge'
    elif y in (34,35) and 20<z<24 and i>20 and x%3:
        yield 1,'red' if (x//3)%2 else 'gold'
    # Return walls and the low seaward rail are separate cutaways.
    if 2<=z<32 and 4<=y<=40 and i>=43:
        beam = y in (6,7,20,21,36,37)
        if beam or z<8 or z>=25:
            yield 4 if x<24 else 5,('green' if beam else 'pine' if z in (7,25) else 'oak')
    if y in (4,5) and (z in (7,8) or i in (19,21,39,41) and 1<z<10):
        yield 6,'wood' if z==8 else 'green'
    # Rope-bound delivery crates and a potted herb in the left corner.
    if 8<=x<=14 and 23<=y<=29 and 2<=z<=7:
        yield 0,'rope' if x in (9,13) else 'edge' if z in (2,7) else 'oak' if x%2 else 'wood'
    if 9<=x<=12 and 24<=y<=27 and 8<=z<11:
        yield 0,'wash' if z==10 else 'green'
    if 7<=x<=14 and 23<=y<=28 and 11<=z<16 and abs(x-11)+abs(y-25)+z<=17:
        yield 0,('leaf','plant','moss')[(x+y+z)%3]
    if y==43 and z in (12,13,21,22,28,29) and x in (5,14,21,27,39,45):
        yield 2 if (x+z//6)%2 else 3,'rain'


def counter(x,y,z):
    # One cell is 3 cm. The pad on the left is level with the signature box.
    x,y,h = round((x+1)*24-.5),round((y+1)*24-.5),round(z*24-.5)
    if 2<=x<=45 and 9<=y<=38:
        if 25<=h<=28:
            yield 0,'pine' if h==28 and y%6 else 'gold' if h==26 else 'oak'
        if 4<=x<=43 and 11<=y<=36 and h<25:
            c = 'green' if x%12 else 'shadow'
            if y==11 and x%12 in (6,7) and h in (8,17):
                c='brass'
            elif h in (1,2,12,21,23):
                c='wood' if h==2 else 'edge'
            yield 0,c
        if 15<=x<=35 and 12<=y<=28 and h==29:
            yield 0,'crease' if y in (13,18,26) and 16<x<34 else 'paper'
        if 4<=x<=14 and 17<=y<=27 and h==29:
            yield 0,'plum' if 5<=x<=13 and 18<=y<=26 else 'bronze'
        if 36<=x<=42 and 20<=y<=26 and 29<=h<34:
            yield 0,'gold' if h==32 else 'ink'
        if x==39 and 21<=y<=23 and 34<=h<43:
            yield 0,'cream'
        if 34<=x<=38 and 21<=y<=22 and 37<=h<=45 and 39-x<min(46-h,h-36):
            yield 0,'light'
        if h==30 and y in (20,24) and x in (17,18,25,26):
            yield 2 if x<20 else 3,'plum'
        if h==30 and y in (19,21,23,25) and x in (19,27):
            yield 2 if x<20 else 3,'lilac'
    # A moving brass dressing mirror and the key to the pump.
    radius=(x-11)**2+(h-38)**2
    if y==34 and radius<54:
        yield 1,'gold' if radius>=32 else 'paper' if (x+h)%9<3 else 'sea'
    elif y==34 and x in (10,11,12) and 29<=h<33:
        yield 0,'bronze'
    if h==29 and ((30<=x<=34 and 30<=y<=34 and (x in (30,34) or y in (30,34)))
                  or (21<=x<=29 and y==32) or (x in (21,24) and 30<=y<=31)):
        yield 0,'brass'


if __name__=='__main__':
    folder=Path(__file__).resolve().parents[2]/'assets/voxygen/voxel/orun'
    for name,paint in [('harbour',room),('inkpad',counter)]:
        path=folder/(name+'.vox')
        data=encode(48,paint,PAINT,7 if name=="harbour" else 4)
        if '--check' in sys.argv:
            if data!=path.read_bytes():
                sys.exit(f'Rebake {name}')
        else:
            path.write_bytes(data)
