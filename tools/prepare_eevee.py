"""Prepare a pinned Eevee sample for a private local prototype. Requires Pillow."""
from pathlib import Path
import hashlib
import io
import json
import struct
import urllib.request
import xml.etree.ElementTree as ET
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
REV = "da3105522997824b07237170d98070b537cecede"
BASE = f"https://raw.githubusercontent.com/PMDCollab/SpriteCollab/{REV}/"
ACTIONS = ("Idle", "Walk", "Sleep", "Eat", "Wake", "Hop")
CACHE = ROOT / "private_assets" / REV


def bgra(image):
    rgba = image.get_flattened_data() if hasattr(image, "get_flattened_data") else image.getdata()
    return bytes(value for r, g, b, a in rgba
                 for value in ((b*a+127)//255, (g*a+127)//255, (r*a+127)//255, a))


def animation_node(nodes, name):
    visited = set()
    while name in nodes and name not in visited:
        visited.add(name)
        target = nodes[name].findtext("CopyOf")
        if not target:
            return name, nodes[name]
        name = target
    raise ValueError(f"Missing or circular animation reference: {name}")


def export_clip(path, sheet, offsets, w, h, ticks):
    rows = sheet.height // h
    if rows not in (1, 8):
        raise ValueError(f"{path.name}: expected one or eight directions")
    data = bytearray(struct.pack("<4sIIII", b"PLF2", w, h, len(ticks), rows))
    for row in range(rows):
        for index, duration in enumerate(ticks):
            x, y = index*w, row*h
            box = x, y, x+w, y+h
            frame = sheet.crop(box)
            body = frame.getchannel("A").getbbox()
            marks = offsets.crop(box)
            center = [(i % w, i // w) for i, pixel in enumerate(marks.getdata())
                      if pixel == (0, 0, 0, 255)]
            if not body or len(center) != 1:
                raise ValueError(f"{path.name}: empty frame or missing center at {row}/{index}")
            # The pinned PNGs supply a body center, not a floor marker.
            # Use its X and the bottom of the visible body for the floor anchor.
            data.extend(struct.pack("<III", max(1, (duration * 1000 + 30) // 60),
                                    center[0][0], body[3]))
            data.extend(bgra(frame))
    temporary = path.with_suffix(".tmp")
    temporary.write_bytes(data)
    temporary.replace(path)

def source(relative):
    target = CACHE / relative
    if not target.exists():
        data = urllib.request.urlopen(BASE + relative, timeout=25).read()
        target.parent.mkdir(parents=True, exist_ok=True)
        temporary = target.with_suffix(target.suffix + ".part")
        temporary.write_bytes(data)
        temporary.replace(target)
    return target.read_bytes()

def read_asset(name):
    return source("sprite/0133/" + name)

def main():
    source("LICENSE.md")
    source("README.md")
    credits = read_asset("credits.txt").decode("utf-8-sig").strip()
    xml = read_asset("AnimData.xml")
    nodes = {n.findtext("Name"): n for n in ET.fromstring(xml).findall("Anims/Anim")}
    report = {"species": "0133", "revision": REV, "source": BASE + "sprite/0133/",
              "credits": credits, "xml_sha256": hashlib.sha256(xml).hexdigest(), "actions": {}}
    out = ROOT / "private_assets"
    clips = out / "eevee"
    clips.mkdir(parents=True, exist_ok=True)
    for name in ACTIONS:
        source_name, node = animation_node(nodes, name)
        w, h = int(node.findtext("FrameWidth")), int(node.findtext("FrameHeight"))
        ticks = [int(t.text) for t in node.findall("Durations/Duration")]
        raw = read_asset(source_name + "-Anim.png")
        with Image.open(io.BytesIO(raw)) as loaded:
            sheet = loaded.convert("RGBA")
        if sheet.width != w * len(ticks) or sheet.height % h or min(ticks) < 1:
            raise ValueError(f"{name}: XML and PNG dimensions or timing disagree")
        offset_raw = read_asset(source_name + "-Offsets.png")
        with Image.open(io.BytesIO(offset_raw)) as offsets:
            if offsets.size != sheet.size:
                raise ValueError(f"{name}: offset sheet has the wrong size")
            export_clip(clips / (name.lower() + ".plf"), sheet, offsets.convert("RGBA"), w, h, ticks)
        report["actions"][name] = {"cell": [w, h], "frames": len(ticks), "direction_rows": sheet.height // h,
            "source_ticks": ticks, "png_sha256": hashlib.sha256(raw).hexdigest(),
            "offsets_sha256": hashlib.sha256(offset_raw).hexdigest()}
        if name == "Idle":
            # Fixed preview timing. Source ticks stay intact in the inventory.
            with (out / "idle.bgra.tmp").open("wb") as f:
                f.write(struct.pack("<4sIII", b"PLF1", w*3, h*3, len(ticks)))
                for i in range(len(ticks)):
                    frame = sheet.crop((i*w, 0, (i+1)*w, h))
                    frame = frame.resize((w*3, h*3), Image.Resampling.NEAREST)
                    f.write(bgra(frame))
            (out / "idle.bgra.tmp").replace(out / "idle.bgra")
    report_dir = ROOT / "research"
    report_dir.mkdir(exist_ok=True)
    inventory = report_dir / "eevee-inventory.json"
    if not inventory.is_file() or json.loads(inventory.read_text(encoding="utf-8")) != report:
        inventory.write_text(json.dumps(report, ensure_ascii=False, indent=2)+"\n", encoding="utf-8")
    print("Prepared", len(ACTIONS), "animations in", clips, "and legacy preview in", out / "idle.bgra")

if __name__ == "__main__":
    main()
