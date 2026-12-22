"""Brings tools/i18n/en.txt and tools/i18n/<lang>.txt up to date with the strings the code
marks with t("…") / tf("…"). Existing translations are kept; strings no longer used are dropped;
new strings come from tools/i18n/new.json ({"English": {"ar": "…", …}}), which must cover them.

Run: python -P tools/i18n_sync.py, then python -P tools/gen_i18n.py
"""
import json, re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LANGS = ["ar", "zh", "es", "fr", "de", "pt", "ru", "ja", "tr"]
SKIP = {"Inter", "OpenMono", "Ctrl", "Esc", "Space", "Home", "Shift", "End"}
EXTRA = {"System", "Light", "Dark"}


def used():
    found = set(EXTRA)
    for p in (ROOT / "src").rglob("*.rs"):
        if "i18n" in p.parts or p.name == "tests.rs":
            continue
        s = p.read_text(encoding="utf-8").split("#[cfg(test)]")[0]
        for m in re.finditer(r'\b(?:crate::i18n::)?tf?\(\s*"((?:[^"\\]|\\.)*)"', s):
            found.add(m.group(1).replace('\\"', '"'))
        # Constants passed to t() by name.
        for m in re.finditer(r'\bt\(([A-Z_]+)\)', s):
            c = re.search(rf'const {m.group(1)}: &str =\s*"((?:[^"\\]|\\.)*)"', s)
            if c:
                found.add(c.group(1))
    s = (ROOT / "src/ui/settings_view.rs").read_text(encoding="utf-8")
    block = s[s.index("const SHORTCUTS"):]
    block = block[: block.index("];")]
    found |= {m.group(1) for m in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)"', block)}
    return sorted(found - SKIP)


old = [l for l in (ROOT / "tools/i18n/en.txt").read_text(encoding="utf-8").splitlines() if l]
new_list = used()
extra = json.loads((ROOT / "tools/i18n/new.json").read_text(encoding="utf-8")) if (ROOT / "tools/i18n/new.json").exists() else {}
missing = [e for e in new_list if e not in old and e not in extra]
if missing:
    raise SystemExit("No translations for:\n" + "\n".join(missing))
for lang in LANGS:
    lines = [l.partition("|")[2] for l in (ROOT / f"tools/i18n/{lang}.txt").read_text(encoding="utf-8").splitlines() if l.strip()]
    have = dict(zip(old, lines))
    out = [have[e] if e in have else extra[e][lang] for e in new_list]
    (ROOT / f"tools/i18n/{lang}.txt").write_text("".join(f"{i}|{t}\n" for i, t in enumerate(out, 1)), encoding="utf-8", newline="\n")
(ROOT / "tools/i18n/en.txt").write_text("\n".join(new_list) + "\n", encoding="utf-8", newline="\n")
print(f"{len(new_list)} strings; added {len([e for e in new_list if e not in old])}, dropped {len([e for e in old if e not in new_list])}")
