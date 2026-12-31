"""Wrap the local output of cargo rv-plugin --lesson page for review."""

import html
import json
import re
from pathlib import Path
import sys

page = json.load(sys.stdin)
# In the source tree use the same file as the CLI and mdBook. When
# reviewing a packaged plugin, pass the path to that file explicitly.
helpers = (Path(sys.argv[1]) if len(sys.argv) > 1 else
           Path(__file__).resolve().parents[2] / "rustviz-lib/src/helpers.js")
script = helpers.read_text(encoding="utf-8")
print("""<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Moves, copies and immutable borrows · RustViz</title>
<style>
body { font: 15px/1.5 system-ui, sans-serif; margin: 2em; }
p { max-width: 82ch; overflow-wrap: anywhere; }
main { display: flex; align-items: start; overflow: auto; }
main > div { flex: none; }
svg { display: block; }
@media (prefers-color-scheme: dark) { body { color: #ddd; background: #151920; } }
</style>
<h1>Moves, copies and immutable borrows</h1>
<p>Hover over a name, line, dot, arrow or <i>ƒ</i> on the right to read its explanation.
Numbers link each statement to its source.</p>
<p>A dashed arrow shows an immutable borrow. The arrow back shows where it ends.
Short double dashes mean there is no usable value. Round dots mean a different variable now has that name.
A read used only in a calculation or comparison has no mark.</p>""")
for note in page.get("notes", []):
    names = re.sub(r"`([^`]+)`", r'<code dir="auto">\1</code>', html.escape(note))
    print(f"<p>{names}</p>")
print("<main>")
for key, kind in [("code_panel", "code_panel"), ("timeline_panel", "tl_panel")]:
    print(f'<div class="lesson {kind}">{page[key]}</div>')
print("</main><script>", script, '\nhelpers("lesson");</script></html>')
