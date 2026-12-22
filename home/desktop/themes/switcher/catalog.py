import json
import os

from state import ACTIVE_FILE


def load_themes():
    with open(os.environ["THEMES_CATALOG"], "r", encoding="utf-8") as f:
        return json.load(f)


def current_id(themes):
    try:
        with open(ACTIVE_FILE, "r", encoding="utf-8") as f:
            val = f.read().strip()
        if any(t["id"] == val for t in themes):
            return val
    except OSError:
        pass
    return themes[0]["id"]
