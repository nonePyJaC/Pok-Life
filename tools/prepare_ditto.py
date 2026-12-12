"""Install the pinned Ditto sprites into a new local acceptance profile."""
import argparse
import io
import json
import xml.etree.ElementTree as ET
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image
from prepare_eevee import REV, ROOT, animation_node, export_clip, source


def install_species(profile, number, key_id, species):
    prefix = f"sprite/{number}/"
    nodes = {n.findtext("Name"): n for n in
             ET.fromstring(source(prefix + "AnimData.xml")).findall("Anims/Anim")}
    credits = source(prefix + "credits.txt").decode("utf-8-sig").strip()
    source("LICENSE.md")
    packs = profile / "packs"
    folder = packs / key_id
    manifest = packs / (key_id + ".json")
    if folder.exists() or manifest.exists():
        raise SystemExit("Existing pack files must be preserved.")
    packs.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=packs) as work:
        staged = Path(work) / key_id
        staged.mkdir()
        for action in ("Idle", "Walk", "Sleep", "Eat"):
            pose = "Idle" if action == "Eat" and action not in nodes else action
            key, node = animation_node(nodes, pose)
            ticks = [int(t.text) for t in node.findall("Durations/Duration")]
            w, h = int(node.findtext("FrameWidth")), int(node.findtext("FrameHeight"))
            with Image.open(io.BytesIO(source(prefix + key + "-Anim.png"))) as sheet, \
                 Image.open(io.BytesIO(source(prefix + key + "-Offsets.png"))) as marks:
                if sheet.size != marks.size or sheet.width != w * len(ticks) or sheet.height % h:
                    raise ValueError(f"{action}: inconsistent XML or PNG dimensions")
                export_clip(staged / (action.lower() + ".plf"), sheet.convert("RGBA"),
                            marks.convert("RGBA"), w, h, ticks)
                print(f"{key_id}: {action} from {pose}", len(ticks), sheet.height // h)
        (staged / "credits.txt").write_text(credits + "\n", encoding="utf-8")
        pack = {"version": 1, "species": {key_id: dict(species, source=f"SpriteCollab {number} @ {REV}; see {key_id}/credits.txt")}}
        pending = Path(work) / manifest.name
        pending.write_text(json.dumps(pack, ensure_ascii=False, indent=2), encoding="utf-8")
        staged.rename(folder)
        try:
            pending.rename(manifest)
        except OSError:
            folder.rename(staged)
            raise


def install(profile):
    pack = json.loads((ROOT / "docs/examples/ditto.json").read_text(encoding="utf-8"))
    install_species(profile, "0132", "ditto", pack["species"]["ditto"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    install(parser.parse_args().profile)
