#!/usr/bin/env python3
"""Une HTML, CSS, JS y el WASM en dist/partituras.html."""
import base64, pathlib

root = pathlib.Path(__file__).resolve().parent.parent
web = root / "web"
wasm = (root / "core/target/wasm32-unknown-unknown/release/partituras_core.wasm").read_bytes()
js = f'const WASM = "{base64.b64encode(wasm).decode()}";\n' + (web / "app.js").read_text("utf-8")
html = (web / "index.html").read_text("utf-8")
html = html.replace("/*CSS*/", (web / "style.css").read_text("utf-8")).replace("/*JS*/", js)
license_text = (root / "licenses/Bravura-OFL.txt").read_text("utf-8", "replace").replace("--", "- -")
html += f"<!--\nSignos musicales derivados de Bravura:\n{license_text}\n-->\n"
out = root / "dist/partituras.html"
out.write_text(html, "utf-8")
print(f"{out.relative_to(root)}: {out.stat().st_size // 1024} KB")
