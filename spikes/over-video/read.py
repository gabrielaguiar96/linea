#!/usr/bin/env python3
"""What the recordings of over-video show: read.py <OV_OUT>... prints a line of JSON for each, and leaves sheets of frames.

A frame of the clip says its number (make-clip.sh). What is not the window is magenta (Linux, Windows: the desktop's
colour) or nothing at all (macOS)."""
import json, subprocess, sys, zlib
from pathlib import Path
import numpy as np
from PIL import Image

CORNER = 20

def frames(path):
    if path.suffix == ".raw":
        size = json.loads(Path(f"{path}.json").read_text())
        w, h = size["width"], size["height"]
        with open(path, "rb") as file:
            while len(head := file.read(8)) == 8:
                data = zlib.decompress(file.read(int.from_bytes(file.read(8), "little")), -15)
                pixels = np.frombuffer(data, np.uint8).reshape(h, w, 4)
                yield int.from_bytes(head, "little"), pixels[..., 2::-1], pixels[..., 3] < 128
        return
    said = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height:packet=pts_time", "-of", "json", str(path)], capture_output=True, text=True, check=True).stdout
    said = json.loads(said)
    w, h = said["streams"][0]["width"], said["streams"][0]["height"]
    times = sorted(float(one["pts_time"]) for one in said["packets"])
    tool = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-i", str(path), "-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE)
    for at in times:
        data = tool.stdout.read(w * h * 3)
        if len(data) < w * h * 3:
            break
        pixels = np.frombuffer(data, np.uint8).reshape(h, w, 3)
        yield at * 1000, pixels, (pixels[..., 0] > 225) & (pixels[..., 1] < 30) & (pixels[..., 2] > 225)

def number(pixels, box, at, scale):
    """The clip's frame in `box` (the video's place, in the window's own pixels), drawn as `object-fit: cover`."""
    x, y, w, h = (v * scale for v in box)
    zoom = max(w / 1920, h / 1080)
    left, top = at[0] + x + (w - 1920 * zoom) / 2, at[1] + y + (h - 1080 * zoom) / 2
    value = 0
    for bit in range(12):
        px, py = int(left + (630 + 60 * bit) * zoom), int(top + 540 * zoom)
        level = pixels[py - 1 : py + 2, px - 1 : px + 2].mean()
        if 90 < level < 165:
            return None
        value |= int(level > 128) << bit
    return value

def sheet(images, path, wide=6):
    if not images:
        return
    small = [Image.fromarray(np.where(gone[..., None], np.uint8([255, 0, 255]), pixels)).resize((pixels.shape[1] // 3, pixels.shape[0] // 3)) for pixels, gone in images]
    w, h = small[0].size
    page = Image.new("RGB", (w * wide, h * -(-len(small) // wide)))
    for n, one in enumerate(small):
        page.paste(one, (n % wide * w, n // wide * h))
    page.save(path)

def main(folder):
    folder = Path(folder)
    said = {}
    for line in (folder / "probe.jsonl").read_text().splitlines():
        one = json.loads(line)
        said.setdefault(one["what"], one["said"])
    plays = said["plays"]
    mac = (folder / "fps.raw").exists() or (folder / "resize.raw").exists() or (folder / "form.raw").exists()
    at, scale = ((0, 0), 1) if mac else (plays["at"], plays["scale"])
    found = {"folder": folder.name}
    for path in sorted([*folder.glob("*.raw"), *folder.glob("*.mkv")]):
        kind, kept, numbers, holes, upside, last, changes, times = path.stem, [], [], [], 0, None, [], []
        for n, (ms, pixels, gone) in enumerate(frames(path)):
            times.append(ms)
            if kind == "fps":
                numbers.append(number(pixels, plays["place"], at, scale))
                if n == 20:
                    Image.fromarray(np.dstack([pixels, np.where(gone, 0, 255).astype(np.uint8)])).save(folder / "shot.png")
                continue
            there = ~gone
            rows, columns = np.flatnonzero(there.any(1)), np.flatnonzero(there.any(0))
            if not len(rows):
                holes.append(1.0)
                continue
            inside = gone[rows[0] : rows[-1] + 1, columns[0] : columns[-1] + 1].copy()
            c = int(CORNER * scale)
            for a in (slice(0, c), slice(-c, None)):
                for b in (slice(0, c), slice(-c, None)):
                    inside[a, b] = False
            holes.append(float(inside.mean()))
            # The clip's red is up and its blue is down.
            box = pixels[rows[0] : rows[-1] + 1, columns[0] : columns[-1] + 1].astype(int)
            blue_up = (box[: c, :, 2] - box[: c, :, 0] > 60).mean()
            upside += bool(blue_up > 0.5 and not said["plays"].get("around"))
            small = pixels[::8, ::8].astype(int)
            changes.append(0.0 if last is None else float(np.abs(small - last).mean()))
            last = small
            kept.append((pixels.copy() if len(kept) < 500 else pixels, gone))
        seconds = (times[-1] - times[0]) / 1000 if len(times) > 1 else 0
        if kind == "fps":
            read = [one for one in numbers if one is not None]
            steps = np.diff(read) if len(read) > 1 else np.array([0])
            found["fps"] = {"recorded": round(len(times) / seconds, 1), "clip": round(len(set(read)) / seconds, 1), "span": int(read[-1] - read[0]) if read else None, "skipped": int(sum(s - 1 for s in steps if s > 1)), "back": int((steps < 0).sum()), "unread": len(numbers) - len(read)}
            continue
        holes = np.array(holes)
        found[kind] = {"recorded": round(len(times) / seconds, 1), "frames": len(times), "withHoles": int((holes > 0.002).sum()), "worstHolePercent": round(float(holes.max() * 100), 1), "meanHolePercentWhile": round(float(holes[holes > 0.002].mean() * 100), 1) if (holes > 0.002).any() else 0, "upsideDown": upside}
        if kind == "resize":
            worst = [int(i) for i in np.argsort(-holes)[:6]]
            picked = sorted(set(worst + list(range(len(kept) // 7, len(kept), max(1, len(kept) // 14)))))[:18]
        else:
            # Around the biggest changes.
            most = int(np.argmax(changes))
            picked = range(max(0, most - 6), min(len(kept), most + 12))
        sheet([kept[i] for i in picked if i < len(kept)], folder / f"{kind}.png")
    print(json.dumps(found))

for one in sys.argv[1:]:
    main(one)
