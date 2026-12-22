import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path


class LibreOfficeTest(unittest.TestCase):
    def test_activation_preserves_other_settings(self):
        script = Path(__file__).with_name("libreoffice-locale.py")
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "user/registrymodifications.xcu"
            command = [sys.executable, script, dest]
            subprocess.run(command, check=True)
            tree = ET.parse(dest)
            tree.find("item/prop/value").text = "en"
            ET.SubElement(tree.getroot(), "item", {"other": "keep"})
            tree.write(dest)
            for _ in range(2):
                subprocess.run(command, check=True)
            root = ET.parse(dest)
            self.assertIsNotNone(root.find("item[@other='keep']"))
            self.assertEqual([v.text for v in root.findall("item/prop/value")], ["ru"])
