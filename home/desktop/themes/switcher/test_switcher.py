import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import catalog
import cli


class SwitcherTest(unittest.TestCase):
    def test_switch_and_restore(self):
        source = Path(__file__).resolve().parents[2] / "rices/dasi/themes.json"
        themes = json.loads(source.read_text())
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "theme"
            template = Path(tmp) / "starship.toml"
            template.write_text('palette = "active"\n')
            with (
                patch.dict(os.environ, THEMES_CATALOG=str(source), STARSHIP_TEMPLATE=str(template)),
                patch.object(cli, "THEME_DIR", str(dest)),
                patch.object(catalog, "ACTIVE_FILE", dest / "active"),
                patch.object(cli, "reload_apps") as reload_apps,
            ):
                self.assertEqual(catalog.current_id(themes), themes[0]["id"])
                for theme in catalog.load_themes():
                    cli.apply_theme(theme, quiet=True)
                    reload_apps.assert_called_with(theme)
                    self.assertEqual(catalog.current_id(themes), theme["id"])
                    current = json.loads((dest / "current.json").read_text())
                    self.assertEqual(current["accent"], theme[theme["accent"]])
                    self.assertIn(
                        f'overview {{\n    backdrop-color "{current["canvas"]}"',
                        (dest / "niri.kdl").read_text(),
                    )
                    self.assertIn("[palettes.active]", (dest / "starship.toml").read_text())
                    self.assertIn(str(dest / "gitmux.conf"), (dest / "tmux.conf").read_text())
                self.assertEqual({p.name for p in dest.iterdir()}, {
                    "active", "current.json", "niri.kdl", "ghostty.conf", "tmux.conf",
                    "gitmux.conf", "starship.toml", "fish.fish", "nvim.lua", "gtk.css",
                    "btop.theme", "zathura",
                })
                (dest / "active").write_text("no-longer-installed")
                self.assertEqual(catalog.current_id(themes), themes[0]["id"])
