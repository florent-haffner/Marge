#!/usr/bin/env python3
"""Pack the PNGs written by `Relief --export-iconset DIR` into a Windows .ico.

    python3 scripts/make_ico.py DIR packaging/windows/Relief.ico

Each image is stored as PNG, which Windows reads since Vista. Used by `make icons`.
"""

import struct, sys, pathlib
src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
files = [("icon_16x16.png",16),("icon_32x32.png",32),("icon_16x16@2x.png",32),("icon_32x32@2x.png",64),("icon_128x128.png",128),("icon_256x256.png",256)]
seen=set(); imgs=[]
for f,s in files:
    if s in seen: continue
    seen.add(s); imgs.append((s,(src/f).read_bytes()))
hdr=struct.pack("<HHH",0,1,len(imgs)); off=6+16*len(imgs); ents=b""; data=b""
for s,b in imgs:
    d=0 if s>=256 else s
    ents+=struct.pack("<BBBBHHII",d,d,0,0,1,32,len(b),off+len(data)); data+=b
out.write_bytes(hdr+ents+data)
