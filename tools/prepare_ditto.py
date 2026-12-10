"""Install the pinned Ditto sprites into a new local acceptance profile."""
import argparse
import io
import json
import xml.etree.ElementTree as ET
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image
from prepare_eevee import REV, ROOT, animation_node, export_clip, source


def install(profile):
    prefix = "sprite/0132/"
    nodes = {n.findtext("Name"): n for n in
             ET.fromstring(source(prefix + "AnimData.xml")).findall("Anims/Anim")}
    credits = source(prefix + "credits.txt").decode("utf-8-sig").strip()
    source("LICENSE.md")
    packs = profile / "packs"
    folder = packs / "ditto"
    manifest = packs / "ditto.json"
    if folder.exists() or manifest.exists():
        raise SystemExit("Choose a fresh profile to preserve the existing Ditto pack.")
    packs.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=packs) as work:
        staged = Path(work) / "ditto"
        staged.mkdir()
        for action in ("Idle", "Walk", "Sleep", "Eat"):
            key, node = animation_node(nodes, action)
            ticks = [int(t.text) for t in node.findall("Durations/Duration")]
            w, h = int(node.findtext("FrameWidth")), int(node.findtext("FrameHeight"))
            with Image.open(io.BytesIO(source(prefix + key + "-Anim.png"))) as sheet, \
                 Image.open(io.BytesIO(source(prefix + key + "-Offsets.png"))) as marks:
                if sheet.size != marks.size or sheet.width != w * len(ticks) or sheet.height % h:
                    raise ValueError(f"{action}: inconsistent XML or PNG dimensions")
                export_clip(staged / (action.lower() + ".plf"), sheet.convert("RGBA"),
                            marks.convert("RGBA"), w, h, ticks)
                print(action, len(ticks), sheet.height // h)
        (staged / "credits.txt").write_text(credits + "\n", encoding="utf-8")
        pack = json.loads((ROOT / "docs/examples/ditto.json").read_text(encoding="utf-8"))
        pack["species"]["ditto"]["source"] = f"SpriteCollab 0132 @ {REV}; see ditto/credits.txt"
        pending = Path(work) / "ditto.json"
        pending.write_text(json.dumps(pack, ensure_ascii=False, indent=2), encoding="utf-8")
        staged.rename(folder)
        try:
            pending.rename(manifest)
        except OSError:
            folder.rename(staged)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    install(parser.parse_args().profile)
