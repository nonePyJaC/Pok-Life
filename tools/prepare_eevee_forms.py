"""Prepare the three stone evolutions in a local play profile. Requires Pillow."""
import argparse
from pathlib import Path

from prepare_ditto import install_species

FORMS = [
    ("0134", "vaporeon", "水伊布", 45, 50, 55),
    ("0135", "jolteon", "雷伊布", 75, 45, 50),
    ("0136", "flareon", "火伊布", 55, 65, 55),
]


def install(profile):
    for number, key, name, activity, sociability, appetite in FORMS:
        folder = profile / "packs" / key
        manifest = folder.with_suffix(".json")
        if manifest.is_file() and folder.is_dir():
            print(f"{key}: already installed")
            continue
        install_species(profile, number, key, dict(name=name, sprite=key, activity=activity,
                                                  sociability=sociability, appetite=appetite))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    install(parser.parse_args().profile)
