import json
import base64
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
page = (root / "shell.html").read_text()
objects = ["world-grammar.js", "city-grammar.js", "town-plans.js", "settlement-grammar.js", "architecture.js", "terraces.js", "settlements.js", "landmarks.js", "crossings.js", "inner-areas.js", "route-demand.js","voyages.js", "crossing-grammar.js", "gameplay-regions.js", "progression.js", "objects.js", "oxygen.js", "interiors.js", "connectivity.js", "actions.js", "exposure.js", "item-routes.js", "items.js"]
page = page.replace("/*CONNECTIVITY_DRAW*/", (root / "connectivity-draw.js").read_text())
actions = json.loads((root / "actions.json").read_text())
items = json.loads((root / "items.json").read_text())
catalog = json.loads((root / "towns.json").read_text())
page = page.replace("/*OBJECTS*/", "const ActionCatalog="+json.dumps(actions).replace("<",r"\u003c")+";\nconst ItemCatalog="+json.dumps(items).replace("<",r"\u003c")+";\nconst TownCatalog="+json.dumps(catalog).replace("<",r"\u003c")+";\n"+"\n".join((root / name).read_text() for name in objects))
regions = json.loads((root / "regions.json").read_text())
for marker, name in (("GEN", "gen.js"), ("RENDER", "render.js"), ("OBJECT_DRAW", "object-draw.js"), ("STEP_DIAGRAM", "step-diagram.js"), ("GEO", "geography.js"), ("APP", "app.js")):
    source = (root / name).read_text()
    if marker == "OBJECT_DRAW":
        source += "\n" + (root / "town-draw.js").read_text() + "\n" + (root / "interior-draw.js").read_text() + "\n" + (root / "item-draw.js").read_text() + "\n" + (root / "gameplay-draw.js").read_text()
    if marker == "GEN":
        source = "\n".join((root / file).read_text() for file in ("steps.js", "graph-grammar.js", "region-grammar.js")) + "\n" + source
        subprocess.run([sys.executable, str(root / "build-rust.py")], check=True, cwd=root)
        wasm = base64.b64encode((root / "rust-core.wasm").read_bytes()).decode()
        bridge = (root / "rust-core.js").read_text().replace("/*BUILDER_WASM*/''",repr(wasm))
        source = bridge + "\n" + source
        source = source.replace("require('./regions.json')", json.dumps(regions).replace("<", r"\u003c"))
    page = page.replace(f"/*{marker}*/", source)
(root / "world-builder.html").write_text(page)
