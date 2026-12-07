"""Usage: python tools/split_mjpeg.py capture.bin outdir [save]

Split an MJPEG capture into frames and measure how many are corrupted.

A frame counts as corrupt if Pillow can't decode it, or if its entropy-coded data
contains an invalid marker (0xFF followed by something other than 00, D0-D7 or D9),
which is what flipped bits typically produce.
"""
import sys, os, io

src, outdir = sys.argv[1], sys.argv[2]
save = len(sys.argv) > 3
data = open(src, "rb").read()

frames, i = [], 0
while True:
    s = data.find(b"\xff\xd8\xff", i)
    if s < 0:
        break
    e = data.find(b"\xff\xd9", s)
    if e < 0:
        break
    frames.append(data[s:e + 2])
    i = e + 2

from PIL import Image

def bad_markers(f):
    sos = f.find(b"\xff\xda")
    if sos < 0:
        return 99
    seg_len = int.from_bytes(f[sos + 2:sos + 4], "big")
    body = f[sos + 2 + seg_len:-2]
    n, j = 0, body.find(b"\xff")
    while j >= 0 and j + 1 < len(body):
        nxt = body[j + 1]
        if not (nxt == 0x00 or 0xD0 <= nxt <= 0xD7):
            n += 1
        j = body.find(b"\xff", j + 2)
    return n

corrupt = 0
for n, f in enumerate(frames):
    ok = True
    try:
        im = Image.open(io.BytesIO(f)); im.load()
    except Exception:
        ok = False
    bm = bad_markers(f)
    if not ok or bm > 0:
        corrupt += 1
    if save and n < 8:
        open(os.path.join(outdir, f"frame{n:02d}.jpg"), "wb").write(f)
pct = 100 * corrupt / len(frames) if frames else 0
print(f"{len(data)//1024} KB, {len(frames)} frames, corrupt {corrupt} ({pct:.0f}%)")
