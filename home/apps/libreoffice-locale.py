import os
import sys
import tempfile
import xml.etree.ElementTree as ET

OOR = "http://openoffice.org/2001/registry"
XS = "http://www.w3.org/2001/XMLSchema"
XSI = "http://www.w3.org/2001/XMLSchema-instance"
PATH = "/org.openoffice.Office.Linguistic/General"

ET.register_namespace("oor", OOR)
ET.register_namespace("xs", XS)
ET.register_namespace("xsi", XSI)

xcu = sys.argv[1]
os.makedirs(os.path.dirname(xcu), exist_ok=True)
if os.path.exists(xcu) and os.path.getsize(xcu) > 0:
    tree = ET.parse(xcu)
    root = tree.getroot()
else:
    root = ET.Element(f"{{{OOR}}}items")
    tree = ET.ElementTree(root)

for item in list(root):
    if item.tag == "item" and item.get(f"{{{OOR}}}path") == PATH:
        for prop in list(item):
            if prop.tag == "prop" and prop.get(f"{{{OOR}}}name") == "UILocale":
                item.remove(prop)
        if len(item) == 0:
            root.remove(item)

item = ET.SubElement(root, "item", {f"{{{OOR}}}path": PATH})
prop = ET.SubElement(item, "prop", {f"{{{OOR}}}name": "UILocale", f"{{{OOR}}}op": "fuse"})
val = ET.SubElement(prop, "value")
val.text = "ru"

fd, tmp = tempfile.mkstemp(dir=os.path.dirname(xcu), prefix=".xcu-")
try:
    with os.fdopen(fd, "wb") as f:
        tree.write(f, encoding="UTF-8", xml_declaration=True)
    os.replace(tmp, xcu)
except Exception:
    try:
        os.unlink(tmp)
    except OSError:
        pass
    raise
