"""Wrap the verified example panels in one offline reading page.

From the root, pipe the page JSON for while_examples.rs into this file.
"""
import json
from pathlib import Path
import sys

here = Path(__file__).resolve()
script = (here.parents[3] / "rustviz-lib/src/helpers.js").read_text(encoding="utf-8")
page = json.load(sys.stdin)
names = [e["name"] for e in page["inventory"] if e["drawn"]]
assert names == ["make", "take", "replace_then_take", "take_then_replace",
                 "empty_body", "replace_once", "replace_twice"]
assert not page.get("notes")

print("""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Who owns the String on the next trip? · RustViz</title>
<style>
* { box-sizing:border-box }
:root { color-scheme:light dark; --paper:#f5f6f8; --ink:#202a37; --muted:#495c71; --rule:#d6dde5;
        --panel:white; --accent:#963819; --tint:#ffefe5; --key:#175e79 }
@media (prefers-color-scheme:dark) {
 :root { --paper:#141a24; --ink:#ebf1ff; --muted:#c4cada; --rule:#415062; --panel:#202736;
         --accent:#ffbe95; --tint:#482d24; --key:#94d3ee }
}
body { margin:0; background:var(--paper); color:var(--ink); font:16px/1.5 system-ui,sans-serif }
header,main,footer { max-width:1352px; margin:auto; padding:0 20px }
header { padding-block:22px 14px }
h1 { margin:.25em 0; font-size:clamp(24px,3vw,36px); line-height:1.15; letter-spacing:-.035em }
h2 { font-size:21px; margin:1em 0 .4em }
h3 { margin:.4em 0 }
p { max-width:85ch; margin:.5em 0 }
code,pre { font: .94em/1.5 "DejaVu Sans Mono",monospace }
code { color:var(--accent) }
.brand { color:var(--accent); font-size:14px; font-weight:bold; letter-spacing:.06em }
.subtitle { font-weight:normal; margin-left:14px; color:var(--muted) }
nav,.key,.smallnav { display:flex; align-items:center; flex-wrap:wrap; gap:8px 14px }
nav { position:sticky; top:0; z-index:2; padding:10px 0; background:var(--paper) }
button,a { font:600 14px/1.5 system-ui; color:var(--ink); text-decoration:none; padding:5px 10px;
           background:var(--panel); border:1px solid var(--rule); border-radius:6px; cursor:pointer }
button:hover,a:hover,button[aria-current] { background:var(--tint); color:var(--accent) }
#diagram { display:flex; align-items:start; overflow-x:auto; background:var(--panel);
           border:1px solid var(--rule); border-radius:10px; padding-block:4px }
#diagram>div { flex:none; } #diagram svg { display:block }
.key { font-size:14px; color:var(--muted); margin:10px 0 14px; gap:10px 20px }
.key span { display:flex; gap:7px; align-items:center }
.key i { display:inline-block; width:5px; height:21px; border-left:5px solid var(--key) }
.key i.double,.key i.lost { border-inline:2px solid var(--key); width:7px }
.key i.lost { border-inline-style:dashed }
.key b { font-size:18px; color:var(--key) }
.smallnav { display:none; padding:.3em 0 }
.aside { color:var(--muted); font-size:14px }
.examples { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,400px),1fr)); gap:18px }
.examples article { padding:12px 20px; background:var(--panel); border-radius:10px; border:1px solid var(--rule) }
pre { overflow:auto; padding:1em 0; margin:0 }
footer { padding-block:24px; color:var(--muted); font-size:14px }
.tooltip-trigger:focus-visible { outline:2px solid var(--rv-code) }
@media(max-width:1340px) { .smallnav { display:flex } }
@media(max-width:760px) {
 nav { position:static; gap:5px } header,main,footer { padding-inline:12px }
 .smallnav { position:sticky; top:0; background:var(--paper); z-index:2 }
}
@media print {
 :root { color-scheme:light; --paper:white; --ink:black; --muted:#333; --accent:#732e12; --panel:white }
 nav,.smallnav,#svg_tooltip { display:none !important }
 header,main,footer { padding:0 }
 #diagram { overflow:visible; border:0; zoom:0.52 }
 article { break-inside:avoid }
}
</style>
<header>
<div class="brand">RustViz<span class="subtitle">Ownership in a while loop · Rust 2024</span></div>
<h1>Who owns the String on the next trip?</h1>
<p>Try moving <code>s</code> just above line 7. Its thick line lets you borrow it there.
The <strong>Move s</strong> answer says why taking the String would break the call.</p>
</header>
<main>
<nav aria-label="Examples">
<button data-go="1" aria-current="true">All five</button>
<button data-go="4">Replace then take</button><button data-go="11">Take then replace</button>
<button data-go="18">Empty body</button><button data-go="23">Replace once</button>
<button data-go="29">Replace twice</button><a href="#refused">Two compiler errors</a>
</nav>
<p>Hover or tap a mark to see the source it describes. Select <strong>Entry</strong> or
<strong>Again</strong> to trace one arrival. Press Escape to clear the selection.
Follow <strong>Back to 1</strong> to <strong>Again 1</strong> in both columns.
Only <strong>Leave</strong> goes down to the end of the function.</p>
<div class="key" aria-label="Key">
<span><i></i>Read or borrow mutably</span><span><i class="double"></i>Read only</span>
<span><i class="lost"></i>Neither borrow</span><span><b>←</b> Move or copy</span>
<span><b>ƒ</b> Call</span><span><b>▼</b> Drop</span><span><b>▽</b> Possible drop</span>
</div>
<p class="aside">Rust checks both outcomes at every test, even when <code>c</code> stays the same.
Each edit must work on every visit. A thin connecting rail offers no edit.</p>
<div class="smallnav" aria-label="Scroll the drawing">
<button data-x="0">Code</button><button data-x="455">c</button>
<button data-x="638">s</button><button data-x="900">Edit answers</button>
</div>
<div id="diagram" role="region" aria-label="Rust source and ownership columns" tabindex="0">""")
for field in ("code_panel", "timeline_panel"):
    css = "code_panel" if field == "code_panel" else "tl_panel"
    print(f'<div class="lesson {css}">{page[field]}</div>')
print("""</div>
<p class="aside">Thick arrows move a String. Thin arrows pass a copy. Each dot marks an event.
The triangle at an assignment belongs to the old String. RustViz groups private argument
and result transfers with their calls. It leaves out unit results, private storage markers
and cleanup during unwinding. The drawing assumes calls and drops return normally.</p>
<section id="refused">
<h2>Two bodies the compiler rejects</h2>
<p>Keep the same <code>take</code> helper. Rust reports <code>E0382</code> for both functions.
Neither has a drawing.</p>
<div class="examples">
<article><h3>A later trip needs the value</h3>
<pre>fn take_only(c: bool, mut s: String) {
    while c {
        take(s);
    }
}</pre>
<p>The call moves <code>s</code>. Rust checks a path back to that same call
without a new String for <code>s</code>.</p></article>
<article><h3>A second call needs the value</h3>
<pre>fn take_twice(c: bool, mut s: String) {
    while c {
        take(s);
        take(s);
    }
}</pre>
<p>Even within one trip, the second call needs the String that the first call took.
The path back to the first call also lacks a replacement.</p></article>
</div></section>
</main>
<footer>Checked with the Linux dev settings of nightly-2026-05-01. The examples ask about
one added statement at a time, with all other code unchanged.</footer>
<script>""")
print(script)
print("""
helpers("lesson");
const drawing = document.getElementById("diagram");
for (const b of document.querySelectorAll("[data-go]")) {
  b.onclick = () => {
    for (const other of document.querySelectorAll("[data-go]")) other.removeAttribute("aria-current");
    b.setAttribute("aria-current","true");
    if (b.dataset.go === "1") { window.scrollTo(0,0); drawing.scrollLeft=0; return; }
    const line = drawing.querySelector('.code[data-rv-line="'+b.dataset.go+'"]');
    window.scrollBy(0,line.getBoundingClientRect().top - document.querySelector("nav").offsetHeight - 72);
  };
}
for (const b of document.querySelectorAll("[data-x]")) b.onclick = () => {
  drawing.scrollLeft = Number(b.dataset.x);
};
</script></html>""")
