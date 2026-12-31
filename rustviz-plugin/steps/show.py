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
parts = 'data-rv-parts="true"' in page["timeline_panel"]
print("""<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Moves, copies and borrows · RustViz</title>
<style>
body { font: 15px/1.5 system-ui, sans-serif; margin: clamp(12px, 2vw, 28px); }
p { max-width: 82ch; overflow-wrap: anywhere; }
main { display: flex; align-items: start; overflow: auto; }
main > div { flex: none; }
svg { display: block; }
header { max-width: 1120px; }
header h1 { margin: 0; font-size: 1.6em; }
header p { max-width: none; margin: .3em 0; }
header small { letter-spacing: .02em; }
header summary { cursor: pointer; font-weight: 600; }
header summary:hover { text-decoration: underline; }
header .guide { max-width: 80ch; }
@media (min-width: 820px) {
    header small { float: right; margin-top: .7em; }
}
header + main { margin-top: 1em; }
g[data-rv-parts] .tooltip-trigger { cursor: pointer; }
@media (prefers-color-scheme: dark) { body { color: #ddd; background: #151920; } }
</style>""")
if parts:
    print("""<header>
<small>Rust 2024, dev check as on Linux, nightly-2026-05-01, default borrow checker</small>
<h1>Which fields are left?</h1>
<p><b>Dashes rule out borrowing the whole.</b> A field may still be there.
Hover over the line for fields and assignment. Try one edit at a time.</p>
<p>Click, tap or press Enter to pin a field explanation. Scroll to read it. Press Esc or tap outside to close.</p>
<details><summary>How to read the drawing</summary>
<div class="guide">
<p>Each variable has a column. A thick line allows either kind of short borrow.
A double line allows only an immutable borrow. Short dashes allow neither.</p>
<p>Follow the arrows from dot to dot. A thick solid arrow moves a value. A thin one copies it.
A dashed arrow starts a borrow or points back when that borrow ends.
A field name above an arrow tells you which part.</p>
<p>A triangle marks a drop. Read from top to bottom. At a triangle the hover lists
everything dropped there, in order. The drawing follows the program on normal return.</p>
<p>Try a fresh name, a short borrow, or a replacement of the same type from an independent source.
Keep the rest of the program. Set lints aside. Hover or focus to read. Numbers point to the code.</p>
</div></details>
</header>""")
else:
    print("""<h1>Moves, copies and borrows</h1>
<p>Hover over a mark on the right to read its explanation.
Numbers in the explanation link each statement to its source.</p>
<p>Thick solid arrows move values. Thin solid arrows pass copies. <i>ƒ</i> marks a call.
A triangle marks where Rust drops a whole value. A numbered diamond
identifies one construction in this function. Follow the inputs in
and the result out. For a new variable the inputs can go straight to
its column.</p>
<p>A thin dashed arrow shows an immutable borrow. A thick dashed arrow shows a mutable borrow.
An arrow back or an end dot shows where the borrow ends.
A short borrow by a call can show its end on the outgoing arrow.
Short double dashes mean you can’t use this variable here. Round dots mean a different variable now has that name.
A read used only in a calculation or comparison has no mark.</p>""")
for note in page.get("notes", []):
    names = re.sub(r"`([^`]+)`", r'<code dir="auto">\1</code>', html.escape(note))
    print(f"<p>{names}</p>")
print("<main>")
for key, kind in [("code_panel", "code_panel"), ("timeline_panel", "tl_panel")]:
    print(f'<div class="lesson {kind}">{page[key]}</div>')
print("</main><script>", script, '\nhelpers("lesson");</script></html>')
