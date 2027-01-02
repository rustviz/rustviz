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
<title>Moves, copies and borrows · RustViz</title>
<style>
body { font: 15px/1.5 system-ui, sans-serif; margin: 2em; }
p { max-width: 82ch; overflow-wrap: anywhere; }
main { display: flex; align-items: start; overflow: auto; }
main > div { flex: none; }
svg { display: block; }
@media (prefers-color-scheme: dark) { body { color: #ddd; background: #151920; } }
</style>
<h1>Moves, copies and borrows</h1>
<p>Hover over a mark on the right to read its explanation.
If you see small numbers, they show which parts of the code go with each statement.</p>
<p>Thick solid arrows move values. Thin solid arrows pass copies. <i>ƒ</i> marks a call.
A triangle marks where Rust drops a whole value. A numbered diamond
identifies one construction in this function. Follow the inputs in
and the result out. For a new variable the inputs can go straight to
its column.</p>
<p>A thin dashed arrow shows an immutable borrow. A thick dashed arrow shows a mutable borrow.
An arrow back or an end dot shows where the borrow ends.
A short borrow by a call can show its end on the outgoing arrow.
Short double dashes mean you can’t use this variable here. Round dots mean a different variable now has that name.
A read used only in a calculation or comparison has no arrow.</p>
<p><code>&amp;&amp;</code> and <code>||</code> can split a line too: the first way is for their right side, the second skips it.</p>""")
for note in page.get("notes", []):
    names = re.sub(r"`([^`]+)`", r'<code dir="auto">\1</code>', html.escape(note))
    print(f"<p>{names}</p>")
print("<main>")
for key, kind in [("code_panel", "code_panel"), ("timeline_panel", "tl_panel")]:
    print(f'<div class="lesson {kind}">{page[key]}</div>')
print("</main><script>", script, '\nhelpers("lesson");</script></html>')
