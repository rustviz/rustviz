"""Make one offline reading page from the verified driver outputs."""
from html import escape
import json
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
library = here.parents[2] / "rustviz-lib/src"
folder = Path(sys.argv[1])

examples = [
    ("build_a_pair", "Building a pair",
     "On line 13, follow the two arrows into pair. When does pair own a value? Compare the pair built inside the loop on line 21."),
    ("after_a_read", "Changing a borrowed value",
     "Look just below line 13. Can you read through r again? Then find take_a_ticket on line 53. What happens to ticket on the way out?"),
    ("move_an_address", "Moving a mutable reference",
     "On line 10, m gets the address in r. Why can the new borrow on line 12 prevent another use of m?"),
    ("another_visit", "Exchanging addresses",
     "Look at q just above line 12. Can you assign to q? Can you write through it? Follow r to see why the answers differ."),
    ("borrow_a_local", "Borrowing a local",
     "Look at the dot for book on line 9. Compare the one on line 80. Which book does Rust drop even when the body is skipped?"),
    ("borrow_again", "Borrowing through a reference",
     "Look at r just before and just after line 8. What makes it possible to use r on line 9?"),
    ("where_the_use_is", "Where is the next use?",
     "Try moving s just above line 7. Which line still needs it? Compare the same edit before lines 64 and 71."),
    ("borrow_in_while", "The next iteration",
     "Point at the left arrow in b’s column at line 10. Compare the arrow at line 17. Where does Rust still need r?"),
    ("borrow_across_iterations", "Two borrows at once",
     "Compare the order of look(p) and the assignment to r in the first two loops. Which one lets you change x?"),
    ("choices_in_while", "Choices and moves",
     "Try the lines above and below a choice. Select a fork to follow one arm. The answers to edits still cover every way to that line."),
    ("tests_in_while", "Using a value in the test",
     "Look at the last call to finish on line 29. That call consumes the book even when the body is skipped."),
    ("longer_borrows", "Adding one more read",
     "At line 7, see why a new read of p would affect the assignment to x. The assignment p = r connects their lifetimes."),
    ("borrow_kept_by_a_copy", "Keeping a copy",
     "At line 10, p still points to x. See what the borrow checker knows about y, even after the assignment to r on line 8."),
    ("many_addresses", "When there are too many cases",
     "Rust accepts this loop. The seven references can hold many combinations of addresses. RustViz reports when the drawing would exceed its limit."),
]
print("""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Which use still needs this value? · RustViz</title>
<style>
*{box-sizing:border-box}
:root{color-scheme:light dark;--bg:#f6f5f0;--fg:#1e2b31;--sub:#455c63;--bg-panel:#fff;
 --bg-toolbar:#f7fbfa;--border-strong:#c7d4d4;--key:#066456;--focus:#a73e17;--hint:#e2f1ec}
@media(prefers-color-scheme:dark){
 :root{--bg:#151e25;--fg:#edf2f2;--sub:#bbccce;--bg-panel:#202e36;--bg-toolbar:#273741;
 --border-strong:#49606d;--key:#8ae9d6;--focus:#ffb697;--hint:#224a42}
}
body{margin:auto;background:var(--bg);color:var(--fg);font:16px/1.45 system-ui,sans-serif}
header,nav,main,footer{padding-inline:clamp(12px,3vw,56px)}
header{display:flex;gap:10px 30px;flex-wrap:wrap;align-items:baseline;padding-block:18px 12px}
h1,h2,p{margin:0}
h1{font-size:clamp(23px,2.8vw,36px);letter-spacing:-.035em;line-height:1.18}
.brand{font-weight:720;color:var(--key);letter-spacing:.02em}
h2{font-size:1.28rem;margin-bottom:8px}
header a{margin-left:auto}
a,summary{color:var(--key);text-underline-offset:3px}
nav{position:sticky;top:0;z-index:3;display:flex;gap:8px 16px;align-items:center;flex-wrap:wrap;
 background:var(--bg);padding-block:9px;border-bottom:1px solid var(--border-strong)}
label{display:flex;gap:8px;align-items:center;min-width:0;font-size:.9rem;color:var(--sub)}
nav button,select{min-width:0;max-width:100%;border-radius:7px;padding:.42em .65em;
 font:inherit;cursor:pointer;color:var(--fg);background:var(--bg-panel);border:1px solid var(--border-strong)}
#sets{color:var(--key);font-weight:660}
#position{margin-left:auto;display:flex;gap:5px;font-size:.88rem}
button:hover,select:hover{border-color:var(--key)}
:focus-visible{outline:2px solid var(--focus);outline-offset:2px}
main{padding-top:14px}
#question{color:var(--sub);padding-block:0 14px;max-width:100ch}
#diagram{overflow-x:auto;display:flex;align-items:flex-start;border-radius:12px;
 border:1px solid var(--border-strong);background:var(--bg-panel);padding:6px}
#diagram>div{flex:none}
#diagram svg{display:block}
#notes{color:var(--focus);margin-bottom:9px}
#notes:empty{display:none}
details{background:var(--bg-panel);padding:14px 20px;border:1px solid var(--border-strong);border-radius:10px}
summary{cursor:pointer;font-weight:650}
#errors{padding-top:30px;scroll-margin-top:90px}
#errors>p,footer{margin-block:10px;color:var(--sub);max-width:105ch}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,450px),1fr));gap:14px}
.cards code{color:var(--focus);font-weight:700}
pre,code{font:.94rem/1.55 'DejaVu Sans Mono',monospace}
pre{overflow:auto}
footer{padding-block:16px 38px;font-size:.91rem}
@media(max-width:780px){
 header{gap:4px 14px}
 header h1{order:2;width:100%}
 nav{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:5px}
 label span{display:none}
 select{width:100%;font-size:14px}
 #position{font-size:13px}
 .size{display:none}
}
@media print{nav,header a,#svg_tooltip{display:none!important}
 #diagram{overflow:visible;zoom:.55} details{break-inside:avoid}}
""")
print((library / "key/key.css").read_text())
print("""</style>
<header><span class="brand">RustViz · Rust 2024</span>
<h1>Which use still needs this value?</h1><a href="#errors">Compiler errors</a></header>
<nav aria-label="Browse examples"><label><span>Topic</span><select id="sets" aria-label="Topic">""")
for i, (_, name, _) in enumerate(examples):
    print(f'<option value="{i}">{escape(name)}</option>')
print("""</select></label>""")
print((library / "key/button.html").read_text())
print("""<label><span>Jump to</span><select id="jump" aria-label="Jump to a function"></select></label>
<div id="position"><button id="source">Code</button><button id="columns">Columns</button>
<button class="size" id="size">Full size</button></div>
</nav>
<main>
<p id="question"></p><div id="notes"></div>
<div id="diagram" role="region" aria-label="Rust code and variable columns" tabindex="0"></div>""")
data = []
for i, (stem, name, question) in enumerate(examples):
    page = json.loads((folder / f"{stem}.page.json").read_text())
    funcs = []
    for entry in page["inventory"]:
        if not entry["drawn"]:
            assert entry["notice"] in {"LoopLimit", "TestChoice"}
        funcs.append([entry["heading"]["first"], entry["name"]])
    data.append([question, funcs, page.get("notes", [])])
    print(f'<template id="page{i}">')
    print(f'<div class="lesson code_panel">{page["code_panel"]}</div>')
    print(f'<div class="lesson tl_panel">{page["timeline_panel"]}</div>')
    print('</template>')
print("""<section id="errors">
<h2>Thirteen loops the compiler rejects</h2>
<p>Open a program to see its helper functions and the error Rust reports. The line numbers in a drawing refer to its own group.</p><div class="cards">""")
for stem, skip, answers in [
    ("read_after_a_change", 3, [
        ("E0502", "The final call to read keeps the immutable borrow of numbers alive while push needs a mutable borrow."),
        ("E0499", "On a later iteration prior can hold a mutable reference to second. The call to touch keeps that borrow alive across the new one."),
        ("E0382", "The last test takes the ticket. The assignment in the body cannot give it back on the way out."),
    ]),
    ("keep_a_local", 2, [
        ("E0505", "The call to read needs the borrow of book. Moving book before that call would take away the borrowed value."),
        ("E0597", "The next call to touch can use r after the local book has gone out of scope."),
    ]),
    ("borrow_lasts_too_long", 3, [
        ("E0506", "A later iteration can pass r to read. The assignment to b would change a borrowed value."),
        ("E0505 and E0382", "The next call to read keeps a borrowed, and the next call to take would need a again after the move."),
        ("E0597", "The local String goes out of scope before the next iteration can use its address."),
        ("E0506", "The call after the loop can still need the borrow of b."),
    ]),
    ("borrows_in_conflict", 2, [
        ("E0506", "The copy p keeps the borrow connected across the new assignment to r. Rust still treats x as borrowed."),
        ("E0506", "The next call to look needs r. Rust keeps x borrowed across the assignment."),
        ("E0502", "On a later iteration r can point to y. That prevents borrowing y mutably before look."),
        ("E0381", "The first call to look could read r before its first assignment."),
    ]),
]:
    text = (here / f"{stem}.rs").read_text()
    blocks = text.strip().split("\n\n")
    assert blocks[0].count("fn ") == skip
    for block, (code, words) in zip(blocks[1:], answers, strict=True):
        name = block.split("(")[0][3:].replace("_", " ").capitalize()
        helpers = '\n'.join(line for line in blocks[0].splitlines()
                            if line.split('(')[0][3:] + '(' in block)
        print(f'<details><summary>{escape(name)}</summary>'
              f'<pre>{escape(helpers)}\n\n{escape(block)}</pre>'
              f'<p><code>{code}</code> · {words}</p></details>')
print("""</div></section></main>
<footer>Rust checks both ways through the test. At the closing brace, the arrow on the left goes back to the test. The arrow on the right shows the way out of the loop.
Hover or tap an unfaded line between statements to ask about one edit. A faded line connects events.
RustViz leaves out unit results, private storage markers and cleanup on unwinding.
The examples use Rust 2024 on nightly-2026-05-01 for Linux.</footer>""")
print((library / "key/key.html").read_text())
print("<script>")
print((library / "helpers.js").read_text())
print("const examples = " + json.dumps(data) + ";")
print("""const byId = id => document.getElementById(id);
const drawing = byId('diagram'), sets = byId('sets'), jump = byId('jump');
let dispose, full = false;
function scale() {
    const panels = drawing.querySelectorAll('svg');
    if (!panels.length) return;
    const minWidth = panels[0].viewBox.baseVal.width + 880;
    const factor = full ? 1 : Math.max(.78,Math.min(1,(drawing.clientWidth - 14)/minWidth));
    for (const svg of panels) {
        svg.style.width = (svg.viewBox.baseVal.width * factor) + 'px';
        svg.style.height = (svg.viewBox.baseVal.height * factor) + 'px';
    }
}
function locate() {
    const n = Number(jump.value);
    const line = drawing.querySelector('text[data-rv-line="' + n + '"]');
    if (!line || !n) {window.scrollTo(0,0); return;}
    window.scrollBy(0,line.getBoundingClientRect().top - document.querySelector('nav').offsetHeight - 50);
}
function display() {
    dispose?.();
    const [question, functions, notes] = examples[sets.value];
    jump.replaceChildren(new Option('All functions',0));
    for (const [line,name] of functions) jump.add(new Option(name,line));
    byId('question').textContent = question;
    byId('notes').textContent = notes.join(' ');
    drawing.replaceChildren(byId('page'+sets.value).content.cloneNode(true));
    scale();
    dispose = helpers('lesson');
    drawing.scrollLeft = 0;
    window.scrollTo(0,0);
}
window.addEventListener('resize',scale);
sets.onchange = display;
jump.onchange = locate;
byId('source').onclick = () => drawing.scrollLeft = 0;
byId('columns').onclick = () => drawing.scrollLeft = drawing.querySelector('.code_panel').offsetWidth - 12;
byId('size').onclick = () => {
    full = !full;
    byId('size').textContent = full ? 'Fit' : 'Full size';
    scale();
    locate();
};
display();
</script></html>""")
