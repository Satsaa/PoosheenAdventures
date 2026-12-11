from pathlib import Path


root = Path(__file__).resolve().parent
page = (root / "shell.html").read_text()
for marker, name in (("GEN", "gen.js"), ("RENDER", "render.js"), ("GEO", "geography.js"), ("APP", "app.js")):
    page = page.replace(f"/*{marker}*/", (root / name).read_text())
(root / "world-builder.html").write_text(page)
