#!/usr/bin/env python3
"""Headless preview colour check for PhotoCraft, with no input files.

Drives `photocraft-cli serve` over stdio. Each case makes a one-colour document, reads the centre
pixel of its `doc.render` preview, runs one appearance-preserving colour conversion (Edit >
Convert to Profile), and reads the preview again. A conversion that keeps the document's
appearance should leave the preview where it was.

    python3 repro.py path/to/photocraft-cli [--gpu]

Prints a Markdown table and exits 0 whatever the numbers are; `--require-stable` exits 1 when a
case moves by more than two 8-bit levels.
"""

import base64
import json
import struct
import subprocess
import sys
import tempfile
import zlib

CASES = [
    # name, doc.new params, convert-to-profile id, optional file the new document is saved to and reopened from first
    ("RGB 16-bit gray #5a5a5a, sRGB -> ProPhoto RGB", {"depth": 16, "background": "#5a5a5a", "profile": "srgb"}, "prophoto-compat", None),
    ("RGB 16-bit red #c82b2a, sRGB -> ProPhoto RGB", {"depth": 16, "background": "#c82b2a", "profile": "srgb"}, "prophoto-compat", None),
    ("RGB 8-bit red #c82b2a, sRGB -> Display P3", {"depth": 8, "background": "#c82b2a", "profile": "srgb"}, "display-p3", None),
    ("RGB 8-bit red #c82b2a, sRGB -> Adobe RGB", {"depth": 8, "background": "#c82b2a", "profile": "srgb"}, "adobe-rgb-compat", None),
    ("Grayscale 8-bit #5a5a5a, untagged -> sGray", {"mode": "grayscale", "background": "#5a5a5a"}, "sgray", None),
    ("RGB 32-bit gray #5a5a5a, sRGB -> linear sRGB", {"depth": 32, "background": "#5a5a5a", "profile": "srgb"}, "linear-srgb", None),
    ("OpenEXR file of a 32-bit gray #5a5a5a, as opened -> sRGB", {"depth": 32, "background": "#5a5a5a", "profile": "srgb"}, "srgb", "gray.exr"),
    ("Radiance HDR file of a 32-bit gray #5a5a5a, as opened -> sRGB", {"depth": 32, "background": "#5a5a5a", "profile": "srgb"}, "srgb", "gray.hdr"),
    ("RGB 8-bit gray #5a5a5a, sRGB -> sRGB (control)", {"depth": 8, "background": "#5a5a5a", "profile": "srgb"}, "srgb", None),
]


def png_info(data):
    """(width, height, chunk names, centre pixel as a tuple of 8-bit values) of a non-interlaced PNG."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, chunks, idat, header = 8, [], b"", None
    while pos + 8 <= len(data):
        length, kind = struct.unpack(">I4s", data[pos : pos + 8])
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        chunks.append(kind.decode("ascii"))
        if kind == b"IHDR":
            header = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat += body
    width, height, depth, colour, _, _, interlace = header
    if interlace or depth not in (8, 16):
        raise ValueError(f"unsupported PNG: depth {depth}, interlace {interlace}")
    channels = {0: 1, 2: 3, 4: 2, 6: 4}[colour]
    bpp = channels * depth // 8
    stride = width * bpp
    raw = zlib.decompress(idat)
    rows, prev = [], bytearray(stride)
    for y in range(height):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        prev = line
    x, y = width // 2, height // 2
    step = depth // 8
    pixel = tuple(rows[y][x * bpp + k * step] for k in range(channels))
    return width, height, chunks, pixel


class Serve:
    def __init__(self, cli, root, gpu):
        args = [cli, "serve", "--gpu" if gpu else "--no-gpu", "--automation-read-root", root, "--automation-write-root", root]
        self.proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.next_id = 0

    def call(self, method, params=None):
        self.next_id += 1
        line = json.dumps({"id": self.next_id, "method": method, "params": params or {}})
        self.proc.stdin.write(line.encode("utf-8") + b"\n")
        self.proc.stdin.flush()
        reply = json.loads(self.proc.stdout.readline().decode("utf-8"))
        if not reply.get("ok"):
            raise RuntimeError(f"{method} failed: {json.dumps(reply.get('error'))}")
        return reply.get("result")

    def execute(self, command, params=None):
        return self.call("engine.execute", {"command": command, "params": params or {}})

    def preview(self, max_side):
        result = self.call("doc.render", {"maxSide": max_side})
        info = png_info(base64.b64decode(result["base64"]))
        return info, result.get("warnings") or []

    def close(self):
        self.proc.stdin.close()
        self.proc.wait(timeout=60)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    flags = {a for a in sys.argv[1:] if a.startswith("--")}
    if len(args) != 1:
        sys.exit(__doc__)
    gpu = "--gpu" in flags
    rows, moved = [], 0
    with tempfile.TemporaryDirectory() as root:
        serve = Serve(args[0], root, gpu)
        try:
            for name, new, profile, file in CASES:
                serve.call("doc.new", {"width": 64, "height": 64, **new})
                if file:
                    serve.call("doc.save", {"path": file})
                    serve.call("doc.close")
                    serve.call("doc.open", {"path": file})
                results = []
                for stage in ("before", "after"):
                    if stage == "after":
                        serve.execute("edit.convertToProfile", {"profile": profile})
                    for max_side in (16, 0):
                        (width, height, chunks, pixel), warnings = serve.preview(max_side)
                        results.append((stage, max_side, width, height, chunks, pixel, warnings))
                serve.call("doc.close")
                colour = lambda r: r[5][:3] if len(r[5]) >= 3 else r[5][:1] * 3
                for max_side in (16, 0):
                    before = next(r for r in results if r[0] == "before" and r[1] == max_side)
                    after = next(r for r in results if r[0] == "after" and r[1] == max_side)
                    delta = max(abs(a - b) for a, b in zip(colour(before), colour(after)))
                    moved += delta > 2
                    tagged = sorted({c for c in before[4] + after[4] if c in ("iCCP", "sRGB", "gAMA", "cHRM", "cICP")})
                    rows.append(
                        (
                            name,
                            "scaled (maxSide 16)" if max_side else "full size (maxSide 0)",
                            ",".join(map(str, colour(before))),
                            ",".join(map(str, colour(after))),
                            str(delta),
                            ", ".join(tagged) or "none",
                            "; ".join(dict.fromkeys(before[6] + after[6])) or "",
                        )
                    )
        finally:
            serve.close()
    head = ("case", "preview", "before the conversion", "after the conversion", "largest change", "PNG colour chunks", "warnings")
    print("| " + " | ".join(head) + " |")
    print("|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(row) + " |")
    print(f"\n{moved} of {len(rows)} previews moved by more than two 8-bit levels ({'GPU requested' if gpu else 'CPU'}).")
    if "--require-stable" in flags and moved:
        sys.exit(1)


if __name__ == "__main__":
    main()
