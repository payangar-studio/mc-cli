"""Search over the vanilla texture index that mc-cli builds. No Qt here, so
that it runs outside Krita too."""

import unicodedata

# Words for the first directory under textures/, in English and French.
CATEGORIES = {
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

# Words that neither the names nor the game tags of a texture carry, both
# languages: "bois" finds the logs and planks, named "Buche de chene".
SYNONYMS = {
    "bois": ["wood", "log", "plank"],
    "wood": ["log", "plank"],
    "buche": ["log"],
    "planche": ["plank"],
    "pierre": ["stone", "roche"],
    "minerai": ["ore"],
    "laine": ["wool"],
    "verre": ["glass"],
    "feuille": ["leaves", "leaf"],
    "porte": ["door"],
    "outil": ["tool", "pickaxe", "axe", "shovel", "hoe"],
    "arme": ["sword", "bow", "crossbow", "trident", "mace"],
}


def normalize(text):
    """Lower case, without accents."""
    text = unicodedata.normalize("NFD", text.lower())
    return "".join(c for c in text if unicodedata.category(c) != "Mn")


def prepare(entries):
    """Adds to each index entry the text it is searched by."""
    for e in entries:
        words = [
            e["path"][: -len(".png")].replace("/", " ").replace("_", " "),
            *CATEGORIES.get(e["category"], [e["category"]]),
            *e["en"],
            *e["fr"],
            *(t.replace("_", " ") for t in e["tags"]),
        ]
        e["search"] = normalize(" ".join(words))
        e["words"] = e["search"].split()
    return entries


def _score(token, entry):
    """3 for a whole word, 2 for a word prefix, 1 for a substring, 0 for no
    match. A synonym scores one less, and never as a substring: "log" is in
    "catalogue"."""
    best = 0
    for i, t in enumerate([token, *SYNONYMS.get(token, [])]):
        penalty = 0 if i == 0 else 1
        if t in entry["words"]:
            best = max(best, 3 - penalty)
        elif any(w.startswith(t) for w in entry["words"]):
            best = max(best, 2 - penalty)
        elif i == 0 and t in entry["search"]:
            best = max(best, 1)
    return best


def search(entries, query):
    """The entries matching every word of the query, best first, shortest
    path first on a tie. An empty query keeps the index order."""
    tokens = normalize(query).split()
    if not tokens:
        return list(entries)
    scored = []
    for e in entries:
        total = 0
        for t in tokens:
            s = _score(t, e)
            if not s:
                break
            total += s
        else:
            scored.append((-total, len(e["path"]), e["path"], e))
    scored.sort(key=lambda x: x[:3])
    return [e for *_, e in scored]
