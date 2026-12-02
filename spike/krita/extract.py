"""Spike: extract the vanilla textures of a Minecraft version and build a
bilingual search index for the Krita docker.

    python3 extract.py 26.3

Writes <cache>/<version>/textures/**.png and <cache>/<version>/index.json.
FIXME: fake. Hard-coded Linux cache path, no checksum check, no error handling.
"""

import io
import json
import re
import sys
import urllib.request
import zipfile
from pathlib import Path

MANIFEST = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
RESOURCES = "https://resources.download.minecraft.net"
CACHE = Path.home() / ".cache" / "mc-textures"  # FIXME: fake, use `directories`

# Category tags, from the first directory under textures/, in both languages.
TAGS = {
    "gui": ["gui", "interface", "ui", "menu", "ecran"],
    "block": ["block", "bloc"],
    "item": ["item", "objet"],
    "entity": ["entity", "entite", "mob", "creature"],
    "particle": ["particle", "particule"],
    "environment": ["environment", "environnement", "ciel", "sky"],
    "painting": ["painting", "tableau", "peinture"],
    "mob_effect": ["effect", "effet", "potion"],
    "map": ["map", "carte"],
    "misc": ["misc", "divers"],
    "models": ["armor", "armure", "model", "modele"],
    "trims": ["trim", "garniture", "armure"],
    "font": ["font", "police"],
    "colormap": ["colormap", "couleur"],
}

# Suffixes that name a face or a state, not the thing itself.
NOISE = re.compile(r"_(top|bottom|side|front|back|end|inner|outer|overlay|on|off|"
                   r"open|closed|lit|stage\d+|\d+)$")


def get(url):
    with urllib.request.urlopen(url) as r:
        return r.read()


def strip_accents(s):
    import unicodedata
    return "".join(c for c in unicodedata.normalize("NFD", s) if unicodedata.category(c) != "Mn")


# Gameplay tags that say nothing about what a thing looks like.
TAG_NOISE = re.compile(r"incorrect_for|mineable|needs_|_can_|efficient|enchantable|"
                       r"replaceable|dampens|occludes|overrides|cannot|prevent|spawnable|"
                       r"breaks|ignite|_tool$|^supports?_|^blocks_|^causes_|^turns_|"
                       r"convertible|grows|holdable|melts|diggable|swallowable|archetype|"
                       r"boost|fuel|hatch|substrate|dolphin|plantable|/")


def load_tags(jar):
    """Block and item tags of the jar, resolved: id -> set of tag names."""
    raw = {}
    for name in jar.namelist():
        m = re.match(r"data/minecraft/tags/(block|item)/(.+)\.json$", name)
        if m:
            raw.setdefault(m.group(2), []).extend(json.loads(jar.read(name))["values"])

    def members(tag, seen=()):
        out = set()
        for v in raw.get(tag, []):
            v = v["id"] if isinstance(v, dict) else v
            if v.startswith("#"):
                sub = v[1:].split(":")[-1]
                if sub not in seen:
                    out |= members(sub, (*seen, tag))
            else:
                out.add(v.split(":")[-1])
        return out

    by_id = {}
    for tag in raw:
        if TAG_NOISE.search(tag):
            continue
        for i in members(tag):
            by_id.setdefault(i, set()).add(tag)
    return by_id


def main(version):
    out = CACHE / version
    manifest = json.loads(get(MANIFEST))
    meta_url = next(v["url"] for v in manifest["versions"] if v["id"] == version)
    meta = json.loads(get(meta_url))
    jar = zipfile.ZipFile(io.BytesIO(get(meta["downloads"]["client"]["url"])))

    assets = json.loads(get(meta["assetIndex"]["url"]))["objects"]
    h = assets["minecraft/lang/fr_fr.json"]["hash"]
    fr = json.loads(get(f"{RESOURCES}/{h[:2]}/{h}"))
    en = json.loads(jar.read("assets/minecraft/lang/en_us.json"))

    # Lang keys indexed by their last segment: "horse" -> ["entity.minecraft.horse", ...]
    by_id = {}
    for key in en:
        parts = key.split(".")
        if len(parts) == 3 and parts[1] == "minecraft":
            by_id.setdefault(parts[2], []).append(key)

    tags = load_tags(jar)

    prefix = "assets/minecraft/textures/"
    entries = []
    for name in jar.namelist():
        if not (name.startswith(prefix) and name.endswith(".png")):
            continue
        rel = name[len(prefix):]
        target = out / "textures" / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(jar.read(name))

        segments = rel[:-4].split("/")
        ids = set()
        for seg in segments:
            ids.add(seg)
            ids.add(NOISE.sub("", seg))
        names_en, names_fr = set(), set()
        for i in ids:
            for key in by_id.get(i, []):
                names_en.add(en[key])
                if key in fr:
                    names_fr.add(fr[key])
        categories = TAGS.get(segments[0], [segments[0]])
        game_tags = sorted({t for i in ids for t in tags.get(i, ())})
        words = " ".join([rel.replace("/", " ").replace("_", " ")[:-4], *categories,
                          *names_en, *names_fr, *(t.replace("_", " ") for t in game_tags)])
        entries.append({
            "path": rel,
            "category": segments[0],
            "en": sorted(names_en),
            "fr": sorted(names_fr),
            "tags": game_tags,
            "search": strip_accents(words.lower()),
        })

    (out / "index.json").write_text(json.dumps(entries, ensure_ascii=False))
    print(f"{len(entries)} textures -> {out}")


if __name__ == "__main__":
    main(sys.argv[1])
