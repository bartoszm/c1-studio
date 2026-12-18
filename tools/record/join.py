"""Joins two recordings (frame-NNNN.jpg + times.json, as drive.mjs writes them) into one,
the second after the first's last frame has been held `--hold` seconds: a clip recorded
in two parts, the app's and a browser's (`<name>.browser.mjs`).

usage: python join.py <first dir> <second dir> <out dir> [--hold 1.2]
"""
import argparse
import json
import shutil
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("first", type=Path)
ap.add_argument("second", type=Path)
ap.add_argument("out", type=Path)
ap.add_argument("--hold", type=float, default=1.2)
a = ap.parse_args()

shutil.rmtree(a.out, ignore_errors=True)
a.out.mkdir(parents=True)
times = []
for k, part in enumerate([a.first, a.second]):
    t = json.loads((part / "times.json").read_text())
    files = sorted(part.glob("frame-*.jpg"))
    assert files and len(files) == len(t), (part, len(files), len(t))
    shift = 0.0 if k == 0 else times[-1] + a.hold - t[0]
    for f, at in zip(files, t):
        shutil.copyfile(f, a.out / f"frame-{len(times):04d}.jpg")
        times.append(at + shift)
(a.out / "times.json").write_text(json.dumps(times))
print(f"{a.out}: {len(times)} frames, {times[-1] - times[0]:.1f} s")
