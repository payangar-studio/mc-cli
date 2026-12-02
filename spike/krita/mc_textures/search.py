"""Search over the texture index. Pure Python, no Qt, so it runs outside Krita too."""

import unicodedata


def normalize(s):
    s = unicodedata.normalize("NFD", s.lower())
    return "".join(c for c in s if unicodedata.category(c) != "Mn")


# Words a texture's names and tags do not carry, both languages.
# FIXME: fake, a seed list; the durable version needs a curated table.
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


def _matches(token, words, hay):
    """3 whole word, 2 prefix, 1 substring, 0 none; synonyms count one less."""
    best = 0
    for i, t in enumerate([token, *SYNONYMS.get(token, [])]):
        bonus = 0 if i == 0 else 1
        if t in words:
            best = max(best, 3 - bonus)
        elif any(w.startswith(t) for w in words):
            best = max(best, 2 - bonus)
        elif i == 0 and t in hay:  # substrings of synonyms are noise ("log" in "catalogue")
            best = max(best, 1)
    return best


def search(entries, query, limit=300):
    """Every word of the query must appear; whole words score above prefixes,
    prefixes above substrings, short paths first on ties."""
    tokens = normalize(query).split()
    if not tokens:
        return entries[:limit]
    scored = []
    for e in entries:
        hay = e["search"]
        words = hay.split()
        score = 0
        for t in tokens:
            m = _matches(t, words, hay)
            if not m:
                break
            score += m
        else:
            scored.append((-score, len(e["path"]), e))
    scored.sort(key=lambda x: (x[0], x[1]))
    return [e for _, _, e in scored[:limit]]
