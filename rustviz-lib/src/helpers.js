// Tooltip + cross-panel highlighting glue for RustViz visualizations.
//
// A "visualization" is a pair of SVGs that share a class name —
// `<… class="example-N code_panel">` for the code panel and
// `<… class="example-N tl_panel">` for the timeline. The two are
// either:
//   - <object> tags loading external .svg files (mdbook output), or
//   - inline <svg> elements (CLI --html output, single-file).
//
// `panelRoot()` papers over the difference: for an <object> we
// reach into its contentDocument; for an inline <svg> the element
// IS the root. Everything downstream uses element-scoped query
// methods (querySelector, getElementsByClassName on the root)
// instead of Document-scoped getElementById, so the same code runs
// in both modes without further branching.

// The playground serves a copy of this file (`playground/src/main.rs` checks
// that it is one). A panel is an <object> (mdbook), a bare inline <svg>
// (`rustviz html`), or a wrapper element holding an <svg> (playground).
function panelRoot(panel) {
    if (!panel) return null;
    if (panel.contentDocument) return panel.contentDocument.documentElement;
    if (panel.tagName && panel.tagName.toLowerCase() === 'svg') return panel;
    return panel.querySelector ? panel.querySelector('svg') : null;
}
function panelOwnerDocument(panel) {
    if (panel && panel.contentDocument) return panel.contentDocument;
    return document;
}

function helpers(classname) {
    // mdbook 0.4 wrapped the chapter in `<div id="page-wrapper">`;
    // 0.5 renamed it to `#mdbook-page-wrapper`. Try the 0.5 id
    // first, then the legacy id; any other page has the box in its body.
    let page = document.querySelector('#mdbook-page-wrapper')
            || document.querySelector('#page-wrapper');
    let tooltip = document.getElementById('svg_tooltip');
    if (!tooltip) {
        tooltip = document.createElement('div');
        tooltip.id = 'svg_tooltip';
        // max-width + overflow-wrap let the browser wrap long
        // tooltips for us — `breakText` used to do this in JS but
        // it tokenized on whitespace, which butchered the inline
        // `<span style="...monospace, monospace !important;">name`
        // wrappers (the cut would land inside the style attribute,
        // leaking attribute fragments into the visible text).
        tooltip.style.cssText = "position: absolute; padding: 0.5em; font-size: 0.75em; border-radius: 8px;" +
                                "font-family: 'Trebuchet MS', Helvetica, sans-serif;" +
                                "background: rgb(70, 70, 70); color: white; z-index: 100; display: none;" +
                                // (in a narrow window: its padding, the gaps and a scroll bar beside it)
                                "max-width: min(360px, calc(100vw - 50px)); overflow-wrap: break-word;" +
                                // never intercept the mouse: if the tooltip sits under the cursor it would
                                // steal the hover, hiding itself and flickering
                                "pointer-events: none;" +
                                // pin the layout box to the page origin so the translate() below is
                                // measured from a known point, whatever margins the host page gives <p>
                                "top: 0; left: 0; margin: 0;";
        if (page) page.parentNode.insertBefore(tooltip, page);
        else document.body.appendChild(tooltip);
    }

    displayFn(classname);
    displayTooltip(tooltip, classname);
}

function displayFn(classname) {
    let vis_num = document.getElementsByClassName(classname);
    let code_obj = vis_num[0];
    let tl_obj = vis_num[1];
    let c_svg = panelRoot(code_obj);
    let tl_svg = panelRoot(tl_obj);
    if (!c_svg || !tl_svg) return;
    let triggers = tl_svg.getElementsByClassName('fn-trigger');
    var functions = c_svg.getElementsByClassName('fn');

    for (let i = 0; i < triggers.length; i++) {
        // helpers() runs on every mouseenter of the container; don't stack listeners
        if (triggers[i].classList.contains('fn-listener')) continue;
        triggers[i].classList.add('fn-listener');
        triggers[i].addEventListener('mouseover', showFn);
        triggers[i].addEventListener('mouseout', hideFn);
    }

    function showFn(evt) {
        let evt_hash = evt.target.dataset.hash;

        for (let i = 0; i < functions.length; i++) {
            if (functions[i].getAttribute('hash') === evt_hash) {
                functions[i].dataset.hash = evt_hash;
            }
        }
    }

    function hideFn() {
        for (let i = 0; i < functions.length; i++) {
            functions[i].dataset.hash = 0;
        }
    }
}

function sizeToFit(object) {
    if (navigator.userAgent.indexOf("Chrome") !== -1) {
        object.addEventListener('load', function() {
            let svg_doc = object.contentDocument;
            let code_width = svg_doc.getElementById('code').getBBox().width;
            let new_width = Math.max(code_width + 30, 400);
            svg_doc.firstChild.setAttribute('width', new_width + 'px');
        }, {once: true});
    }
    else {
        if (object.contentDocument.readyState === "complete") {
            let svg_doc = object.contentDocument;
            let code_width = svg_doc.getElementById('code').getBBox().width;
            let new_width = Math.max(code_width + 30, 400);
            svg_doc.firstChild.setAttribute('width', new_width + 'px');
        }
    }
}


// A claim carries the indices of its own source pieces. The words layer
// has already kept each consequence with its claim and named each case.
function showClaims(tooltip, details) {
    const numbered = details.pieces.length > 1;
    const multiple = details.items.length > 1;
    tooltip.replaceChildren();
    let heading, list;
    for (const item of details.items) {
        if (heading !== item.heading || !list) {
            heading = item.heading;
            if (heading) {
                const title = document.createElement('strong');
                title.style.display = 'block';
                title.textContent = heading;
                tooltip.append(title);
            }
            list = multiple ? document.createElement('ul') : tooltip;
            if (multiple) {
                list.style.cssText = 'margin: 0.15em 0; padding-inline-start: 1.25em; list-style: disc;';
                // Set grouped facts apart from any unqualified
                // bullet that follows, without changing its words.
                if (heading) {
                    list.style.borderInlineStart = '2px solid rgba(255,255,255,0.5)';
                    list.style.paddingInlineStart = '1.5em';
                    list.style.marginBlockEnd = '0.45em';
                }
                tooltip.append(list);
            }
        }
        const entry = multiple ? document.createElement('li') : list;
        if (multiple) list.append(entry);
        if (numbered && item.pieces.length) {
            const badge = document.createElement('sup');
            badge.style.cssText = 'font-size: 0.83em; font-weight: bold; margin-right: .35em;';
            badge.textContent = item.pieces.join(', ');
            entry.append(badge);
        }
        entry.append(item.text);
    }
}

// A row can show an entire expression as well as its operands. Assign
// overlapping ranges to separate strokes. Give the smallest ranges
// first choice of where their numbers stand.
function arrangeKeys(text, parts) {
    const ends = [];
    for (const p of parts.slice().sort((a,b) => a.left-b.left || b.right-a.right)) {
        const free = ends.findIndex(x => x <= p.left);
        p.level = free < 0 ? ends.length : free;
        ends[p.level] = p.right;
    }
    const step = Math.min(2, 3 / Math.max(1, ends.length-1));
    const size = p => p.right - p.left;
    const labels = parts.filter(p => p.badge).sort((a,b) => size(a)-size(b) || a.left-b.left);
    for (const p of parts) {
        const y = p.y + 4 + step*p.level;
        p.line.setAttribute('y1', y);
        p.line.setAttribute('y2', y);
        p.line.setAttribute('stroke-width', ends.length === 1 ? 2 : Math.min(1.25, step*0.7));
        if (p.badge && ends.length > 1) p.badge.style.fontSize = '9px';
    }
    if (!labels.length) return;
    // Measure the badges together, before showing the annotation.
    // Font metrics can round differently when the page is scaled.
    // Leave even the descender box above the next row of source.
    const row = text.getBBox();
    const top = row.y+row.height+0.1;
    const next = text.nextElementSibling;
    const bottom = next?.matches('text[data-rv-line]') ? next.getBBox().y-0.1 : Infinity;
    for (const p of labels) {
        let box = p.badge.getBBox();
        if (box.height > bottom-top) {
            p.badge.style.fontSize = (bottom-top)*parseFloat(p.badge.style.fontSize)/box.height+'px';
            box = p.badge.getBBox();
        }
        p.width = box.width;
        p.advance = p.badge.getComputedTextLength();
        p.baseline = Math.max(top-box.y, Math.min(p.y+14, bottom-box.y-box.height));
    }
    function positions(scale) {
        const used = [];
        for (const p of labels) {
            const width = p.width*scale;
            // Prefer ink that belongs only to this piece, e.g. put the
            // key for a whole call beside those for its arguments.
            function room(avoid) {
                let x = p.left, best = null, space = -1;
                for (const r of avoid.sort((a,b) => a.left-b.left).concat({left:p.right})) {
                    const gap = Math.min(r.left,p.right)-x;
                    if (gap >= width && gap > space) {
                        best = x + (gap === size(p) ? 0 : (gap-width)/2);
                        space = gap;
                    }
                    if (r.left >= p.right) break;
                    x = Math.max(x,r.right);
                }
                return best;
            }
            const smaller = parts.filter(q => size(q) < size(p));
            p.x = room(used.concat(smaller)) ?? room(used.slice());
            if (p.x === null) return false;
            used.push({left:p.x-1.5*scale, right:p.x+width+1.5*scale});
        }
        return true;
    }
    // A multi-digit key can itself be wider than the glyph it
    // identifies. Fit the numbers without moving either source edge.
    let scale = 1;
    if (!positions(scale)) {
        let low = 0, high = 1;
        for (let i = 0; i < 12; ++i) {
            const mid = (low+high)/2;
            if (positions(mid)) low = mid;
            else high = mid;
        }
        scale = low;
        positions(scale);
    }
    for (const p of labels) {
        p.badge.setAttribute('x', p.x);
        p.badge.setAttribute('y', p.baseline);
        if (scale < 1) {
            p.badge.setAttribute('textLength', p.advance*scale);
            p.badge.setAttribute('lengthAdjust','spacingAndGlyphs');
        }
    }
}

// Code offsets are UTF-16 positions in the displayed Rust text. SVG measures
// the actual glyphs, including tabs, non-ASCII names and bold keywords.
// The gutter and the initial space live outside the indexed text.
function underlinePieces(code, pieces) {
    const svg = (tag) => code.ownerDocument.createElementNS('http://www.w3.org/2000/svg', tag);
    const row = new Map();
    const annotations = svg('g');
    annotations.classList.add('rv-pieces');
    annotations.style.pointerEvents = 'none';
    for (const [i, ranges] of pieces.entries()) {
        for (const [j, [n, from, to]] of ranges.entries()) {
            if (!row.has(n)) {
                const text = code.querySelector('text[data-rv-line="' + n + '"]');
                if (!text) continue;
                const gutter = text.querySelector('.line-number');
                const skip = gutter ? text.firstChild.textContent.length + gutter.textContent.length : 0;
                row.set(n, { text, skip, parts: [] });
            }
            const {text, skip, parts} = row.get(n);
            if (from >= to || skip + to > text.getNumberOfChars()) continue;
            const a = text.getStartPositionOfChar(skip + from);
            const b = text.getEndPositionOfChar(skip + to - 1);
            const line = svg('line');
            line.setAttribute('class', 'code emph');
            line.setAttribute('data-rv-piece', i + 1);
            line.setAttribute('x1', a.x);
            line.setAttribute('x2', b.x);
            annotations.append(line);
            let badge;
            if (pieces.length > 1 && j === 0) {
                badge = svg('text');
                badge.style.cssText = 'fill: var(--rv-underline, currentColor); font: bold 10px sans-serif;';
                badge.textContent = i + 1;
                annotations.append(badge);
            }
            parts.push({line, badge, left: Math.min(a.x,b.x), right: Math.max(a.x,b.x), y: a.y});
        }
    }
    annotations.style.visibility = 'hidden';
    code.append(annotations);
    for (const {text,parts} of row.values()) arrangeKeys(text, parts);
    annotations.style.removeProperty('visibility');
    return [...row.values()];
}

function displayTooltip(tooltip, classname) {
    let tl_obj = document.getElementsByClassName(classname)[1];
    let tl_svg = panelRoot(tl_obj);
    if (!tl_svg) return;
    let triggers = tl_svg.getElementsByClassName('tooltip-trigger');
    let shared = textsOfOneSpot(triggers);
    giveSignsRoom(tl_svg);

    let time_start = null;
    let active;
    let highlighted = [];
    const byMark = new WeakMap();
    function details(mark) {
        if (!byMark.has(mark)) {
            const raw = mark.getAttribute('data-rv-details');
            byMark.set(mark, raw ? JSON.parse(raw) : null);
        }
        return byMark.get(mark);
    }

    for (let i = 0; i < triggers.length; i++) {
        // prevent adding duplicate listeners
        if (triggers[i].classList.contains('listener')) continue;
        triggers[i].classList.add('listener');

        triggers[i].addEventListener('mousemove', showTooltip);
        triggers[i].addEventListener('mouseleave', hideTooltip);
        triggers[i].addEventListener('mouseenter', insertUnderline);
    }

    function showTooltip(e) {
        if (!time_start) time_start = Date.now();

        // Fill in the text and show the box first: its size decides where it
        // can go without leaving the viewport.
        const mark = e.currentTarget;
        if (mark !== active) {
            const claims = details(mark);
            if (claims) showClaims(tooltip, claims);
            else {
                const text = shared.get(mark) || mark.getAttribute('data-tooltip-text');
                if (!text) return;
                tooltip.innerHTML = text;
            }
            active = mark;
            themeTooltip(tooltip, tl_svg);
            tooltip.style.display = "block";
        }

        const pos = placeTooltip(tooltip, mousePos(e, tl_obj), highlighted);
        tooltip.style.transform = "translate(" + pos.x + "px, " + pos.y + "px)";
        // Wrapping is handled by CSS (max-width + overflow-wrap on
        // the tooltip element itself); no JS string surgery here.
    }

    function hideTooltip(e) {
        tooltip.style.display = 'none';
        tooltip.replaceChildren();
        active = null;
        highlighted = [];

        // Telemetry hook, a no-op by default. RustViz 1 sent every hover
        // to Google Analytics here; that is gone. Only a page that loads
        // rv-telemetry.js (it is loaded only when a telemetry endpoint is
        // configured) defines window.rvTelemetry; it gets the hovered
        // element and when the hover started and ended.
        if (window.rvTelemetry && typeof window.rvTelemetry.tooltipHover === 'function') {
            window.rvTelemetry.tooltipHover(classname, e.currentTarget, time_start, Date.now());
        }
        time_start = null;

        removeUnderline(e, classname);
    }

    // Underlines the code a mark is about: its own line, or the lines it
    // runs along.
    function insertUnderline(e) {
        let code_obj = document.getElementsByClassName(classname + ' code_panel')[0];
        let code_root = panelRoot(code_obj);
        if (!code_root) return;
        // Element-scoped lookup (querySelector) works on both SVG
        // root elements and Document, unlike getElementById.
        let code_g = code_root.querySelector('#code');
        if (!code_g) return;
        removeUnderline(e, classname);
        const claims = details(e.currentTarget);
        if (claims) {
            highlighted = underlinePieces(code_g, claims.pieces);
            return;
        }
        // Compatibility with saved SVGs from before piece-level underlines.
        for (const text of [...code_g.children]) {
            // (A row's dots stand 5 above the foot of its text.)
            let y = parseInt(text.getAttribute('y'));
            if (!isAbout(e.currentTarget, Number(text.getAttribute('data-rv-line')), y - 5)) continue;
            // One SVG line across the line's own measured box.
            let box = text.getBBox();
            let emph = panelOwnerDocument(code_obj).createElementNS('http://www.w3.org/2000/svg', 'line');
            emph.setAttribute('class', 'code emph');
            emph.setAttribute('x1', box.x);
            emph.setAttribute('x2', box.x + box.width);
            emph.setAttribute('y1', y + 4);
            emph.setAttribute('y2', y + 4);
            emph.setAttribute('stroke', 'currentColor');
            emph.setAttribute('stroke-width', '2');
            code_g.appendChild(emph);
        }
    }
}

// The pointer hits a letter's whole box, not its ink: the ƒ above a dot hid
// the line behind it from one row to the next. An unseen circle about the
// size of the letter takes the pointer instead: it leaves some of the line,
// and shows beside an arrow. A sign that made way for an arrow stands on the
// line between two dots: a smaller one leaves a strip of it to point at. (Not
// where another arrow runs over the sign: that would hide a smaller one.)
function giveSignsRoom(tl_svg) {
    for (const sign of tl_svg.querySelectorAll('#functionDot')) {
        if (sign.querySelector('.sign-target')) continue;
        for (const seen of sign.children) seen.style.pointerEvents = 'none';
        const target = sign.ownerDocument.createElementNS('http://www.w3.org/2000/svg', 'circle');
        target.setAttribute('class', 'sign-target');
        target.setAttribute('r', 7);
        target.style.cssText = 'transform: scale(var(--sign-size, 1)); fill: transparent; stroke: none; pointer-events: all;';
        sign.appendChild(target);
    }
    const dots = new Set([...tl_svg.querySelectorAll('circle.tooltip-trigger, .tooltip-trigger circle')].map(d => d.getAttribute('cx') + ' ' + d.getAttribute('cy')));
    const shafts = [...tl_svg.querySelectorAll('.arrow-shaft')].map(l => (l.getAttribute('points') || l.getAttribute('d')).match(/-?[\d.]+/g).map(Number));
    for (const sign of tl_svg.querySelectorAll('use.tooltip-trigger')) {
        const at = [sign.getAttribute('x'), sign.getAttribute('y')];
        if (dots.has(at.join(' '))) {
            // Keep an exposed rim on the dot. It has its own claim.
            if (sign.hasAttribute('data-rv-details')) sign.style.setProperty('--sign-size', '0.45');
            continue;
        }
        if (shafts.some(p => passes(p, Number(at[0]), Number(at[1]), 7))) continue;
        sign.style.setProperty('--sign-size', '0.6');
    }
}

// Does a line through `points` (x, y, x, y, ...) come nearer than `far` to x, y?
function passes(points, x, y, far) {
    for (let i = 0; i + 3 < points.length; i += 2) {
        const [ax, ay, bx, by] = points.slice(i, i + 4), dx = bx - ax, dy = by - ay;
        const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy || 1)));
        if (Math.hypot(ax + t * dx - x, ay + t * dy - y) < far) return true;
    }
    return false;
}

// Older panels used one shared caption for overlapping dots and signs.
// Current panels supply their own distinct claims and function labels.
function textsOfOneSpot(triggers) {
    const spots = new Map();
    for (const mark of triggers) {
        if (mark.hasAttribute('data-rv-details')) continue;
        if (!/^(dot|call)$/.test(mark.getAttribute('data-rv-kind'))) continue;
        const at = mark.matches('circle, use') ? mark : mark.querySelector('circle, use');
        if (!at) continue;
        const spot = (at.getAttribute('cx') || at.getAttribute('x')) + ' ' + (at.getAttribute('cy') || at.getAttribute('y'));
        spots.set(spot, [...(spots.get(spot) || []), mark]);
    }
    const shared = new Map();
    for (const marks of spots.values()) {
        const texts = new Set(marks.map(m => m.getAttribute('data-tooltip-text')).filter(t => t));
        if (texts.size < 2) continue;
        for (const m of marks) shared.set(m, [...texts].join(' '));
    }
    return shared;
}

// The lines a mark is about (`data-rv-line`, `data-rv-line-end`; a header has
// none). A stroke ends at the next line's dot. On its way to or from another
// lane it passes other arms' lines: only its upright part counts.
function isAbout(mark, line, y) {
    const first = Number(mark.getAttribute('data-rv-line'));
    const last = Number(mark.getAttribute('data-rv-line-end')) || first;
    if (!first || line < first || line > last) return false;
    if (!/^(line|branch_line)$/.test(mark.getAttribute('data-rv-kind')) || first === last) return true;
    const p = mark.querySelector('polyline').getAttribute('points').trim().split(/[\s,]+/).map(parseFloat);
    for (let i = 0; i + 3 < p.length; i += 2) {
        if (p[i] === p[i + 2] && y > Math.min(p[i + 1], p[i + 3]) - 2 && y < Math.max(p[i + 1], p[i + 3]) - 2) return true;
    }
    return false;
}

// The tooltip lives in the host page, outside the panels' stylesheet, so
// take its colours from the timeline panel's theme (the plugin's
// themes.rs: --rv-tooltip-bg/-fg/-border). Panels from before themes
// don't set them and get a grey box.
function themeTooltip(tooltip, svg) {
    let view = svg.ownerDocument && svg.ownerDocument.defaultView;
    if (!view) return;
    let cs = view.getComputedStyle(svg);
    let v = (name, fallback) => cs.getPropertyValue(name).trim() || fallback;
    tooltip.style.background = v('--rv-tooltip-bg', 'rgb(70, 70, 70)');
    tooltip.style.color = v('--rv-tooltip-fg', 'white');
    // an outline that takes no layout space (transparent in light)
    tooltip.style.boxShadow = '0 0 0 1px ' + v('--rv-tooltip-border', 'transparent');
}

// Where the pointer is, in viewport coordinates. With <object> embedding
// (mdbook-rustviz), evt.clientX/Y are local to the SVG document, so the
// panel's bounding rect maps them into the viewport. With inline SVG
// (`rustviz html`, the playground), they already are viewport coordinates.
function mousePos(evt, obj) {
    if (obj && obj.contentDocument) {
        let r = obj.getBoundingClientRect();
        return { x: evt.clientX + r.x, y: evt.clientY + r.y };
    }
    return { x: evt.clientX, y: evt.clientY };
}

// Gaps between the pointer and the tooltip box, like a native tooltip: by
// default 12px right of and 16px below the pointer; flipped left its right
// edge is 12px left of the pointer, flipped up its bottom edge 8px above it.
// (`var`: mdBook's print page has this script once for each chapter, and a
// second `const` would be an error.)
var TOOLTIP_DX = 12, TOOLTIP_DY = 16, TOOLTIP_UP_GAP = 8;

// Use the row's actual height and the measured ends of each underline.
// In an object both are local to the SVG viewport, like a mouse event.
function protectedPieces(rows) {
    const ink = [], context = [];
    for (const {text,parts} of rows) {
        const panel = text.ownerDocument !== document && text.ownerDocument.defaultView.frameElement;
        const origin = panel ? panel.getBoundingClientRect() : {left:0,top:0};
        const row = text.getBoundingClientRect();
        const full = {
            left: origin.left + row.left - 3,
            right: origin.left + row.right + 3,
            top: origin.top + row.top - 3,
            bottom: origin.top + row.bottom + 3
        };
        for (const {line,badge} of parts) {
            const span = line.getBoundingClientRect();
            const label = badge ? badge.getBoundingClientRect() : span;
            const bottom = origin.top + Math.max(row.bottom,span.bottom,label.bottom) + 3;
            full.bottom = Math.max(full.bottom,bottom);
            ink.push({
                left: origin.left + Math.min(span.left,label.left) - 3,
                right: origin.left + Math.max(span.right,label.right) + 3,
                top: full.top, bottom
            });
        }
        context.push(full);
    }
    return {context, ink};
}

// Candidate positions for the box begin or end against a protected edge.
// At each x, the remaining forbidden intervals for y form a sorted union.
// Try the usual pointer offset first and only search if it would hide code.
function besidePieces(preferred, limits, size, pieces, mouse) {
    const {x,y} = preferred, {width,height} = size;
    const keep = pieces.concat({
        left:mouse.x-6, right:mouse.x+6, top:mouse.y-6, bottom:mouse.y+6
    });
    if (!keep.some(r => x < r.right && x+width > r.left && y < r.bottom && y+height > r.top))
        return preferred;
    keep.sort((a,b)=>a.top-b.top);
    const candidates = new Set([x,limits.left,limits.right]);
    for (const r of keep) {
        candidates.add(Math.floor(r.left-width));
        candidates.add(Math.ceil(r.right));
    }
    let best, distance = Infinity;
    for (const u of candidates) {
        if (u < limits.left || u > limits.right) continue;
        let start = limits.top;
        function consider(end) {
            if (end < start) return;
            const v = Math.min(end,Math.max(start,y));
            const d = (x-u)**2 + (y-v)**2;
            if (d < distance) { best = {x:u,y:v}; distance = d; }
        }
        for (const r of keep) {
            if (u >= r.right || u+width <= r.left) continue;
            consider(Math.min(limits.bottom,Math.floor(r.top-height)));
            start = Math.max(start,Math.ceil(r.bottom));
        }
        consider(limits.bottom);
    }
    return best;
}

function placeTooltip(tooltip, mouse, highlighted=[]) {
    const margin = 8;
    const vw = document.documentElement.clientWidth || window.innerWidth;
    const vh = window.innerHeight || document.documentElement.clientHeight;
    const width = tooltip.offsetWidth;
    const height = tooltip.offsetHeight;
    let x = mouse.x + TOOLTIP_DX;
    if (x + width > vw - margin) x = mouse.x - TOOLTIP_DX - width;
    let y = mouse.y + TOOLTIP_DY;
    if (y + height > vh - margin) y = mouse.y - TOOLTIP_UP_GAP - height;
    const right = vw - margin - width, bottom = vh - margin - height;
    x = Math.round(Math.max(margin, Math.min(x,right)));
    y = Math.round(Math.max(margin, Math.min(y,bottom)));
    const {context,ink} = protectedPieces(highlighted);
    const place = keep => besidePieces({x,y}, {left:margin,top:margin,right,bottom},
        {width,height}, keep, mouse);
    // Prefer to keep the surrounding expression in view too. Fall
    // back to just the marked ranges on a crowded or narrow page.
    const pos = place(context) || place(ink) || {x,y};
    return {x:pos.x+window.scrollX, y:pos.y+window.scrollY};
}

function removeUnderline(e, classname) {
    let code_obj = document.getElementsByClassName(classname + ' code_panel')[0];
    let code_root = panelRoot(code_obj);
    if (!code_root) return;
    for (const group of code_root.querySelectorAll('.rv-pieces')) group.remove();
    let arr = code_root.getElementsByClassName('emph');
    for (let i = arr.length-1; i >= 0; --i) {
        arr[i].remove();
    }
}
