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
    for name in ACTIONS:
        node = nodes[name]
        w, h = int(node.findtext("FrameWidth")), int(node.findtext("FrameHeight"))
        ticks = [int(t.text) for t in node.findall("Durations/Duration")]
        raw = read_asset(name + "-Anim.png")
        with Image.open(io.BytesIO(raw)) as loaded:
            sheet = loaded.convert("RGBA")
        if sheet.width != w * len(ticks) or sheet.height % h or min(ticks) < 1:
            raise ValueError(f"{name}: XML and PNG dimensions or timing disagree")
        offset_raw = read_asset(name + "-Offsets.png")
        with Image.open(io.BytesIO(offset_raw)) as offsets:
            offsets.load()
            if offsets.size != sheet.size:
                raise ValueError(f"{name}: offset sheet has the wrong size")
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
                    pixels = bytearray()
                    rgba = frame.get_flattened_data() if hasattr(frame, "get_flattened_data") else frame.getdata()
                    for r, g, b, a in rgba:
                        pixels.extend(((b*a+127)//255, (g*a+127)//255, (r*a+127)//255, a))
                    f.write(pixels)
            (out / "idle.bgra.tmp").replace(out / "idle.bgra")
    report_dir = ROOT / "research"
    report_dir.mkdir(exist_ok=True)
    (report_dir / "eevee-inventory.json").write_text(json.dumps(report, ensure_ascii=False, indent=2)+"\n",encoding="utf-8")
    print("Prepared", len(ACTIONS), "verified animation sheets and offset sheets;", out / "idle.bgra")

if __name__ == "__main__":
    main()
