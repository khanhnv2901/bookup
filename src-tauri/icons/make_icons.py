import struct, zlib, sys, os, math
out = sys.argv[1]
def render(n):
    px = bytearray()
    r = n*0.22
    for y in range(n):
        px.append(0)
        for x in range(n):
            # rounded square
            cx = min(max(x, r), n-1-r); cy = min(max(y, r), n-1-r)
            inside = (x-cx)**2 + (y-cy)**2 <= r*r
            if not inside:
                px += bytes((0,0,0,0)); continue
            t = y/n
            col = (int(40+30*t), int(90+40*t), int(170-20*t), 255)
            # book: white page rect with center spine
            u, v = x/n, y/n
            if 0.22 < u < 0.78 and 0.25 < v < 0.75:
                col = (250,248,240,255)
                if abs(u-0.5) < 0.012: col = (180,175,160,255)
                if 0.28 < u < 0.46 and any(abs(v-(0.36+0.09*k)) < 0.012 for k in range(4)): col = (150,150,150,255)
                if 0.54 < u < 0.72 and any(abs(v-(0.36+0.09*k)) < 0.012 for k in range(4)): col = (150,150,150,255)
            px += bytes(col)
    return bytes(px)
def png(n):
    raw = render(n)
    def ch(t, d):
        c = struct.pack('>I', len(d)) + t + d
        return c + struct.pack('>I', zlib.crc32(t+d) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + ch(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + ch(b'IDAT', zlib.compress(raw, 9)) + ch(b'IEND', b'')
for name, n in (('32x32.png',32),('128x128.png',128),('128x128@2x.png',256),('icon.png',512)):
    open(os.path.join(out,name),'wb').write(png(n))
# ico với các mục PNG, tới 256
sizes=[16,24,32,48,64,128,256]
imgs=[png(s) for s in sizes]
hdr=struct.pack('<HHH',0,1,len(sizes)); off=6+16*len(sizes); ent=b''; body=b''
for s,i in zip(sizes,imgs):
    ent+=struct.pack('<BBBBHHII', s%256, s%256, 0,0,1,32,len(i),off+len(body)); body+=i
open(os.path.join(out,'icon.ico'),'wb').write(hdr+ent+body)
# icns (macOS) với các mục PNG: ic07 128, ic08 256, ic09 512
chunks=b''
for typ,n in ((b'ic07',128),(b'ic08',256),(b'ic09',512)):
    d=png(n); chunks+=typ+struct.pack('>I',8+len(d))+d
open(os.path.join(out,'icon.icns'),'wb').write(b'icns'+struct.pack('>I',8+len(chunks))+chunks)
