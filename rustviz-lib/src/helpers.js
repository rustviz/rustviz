// Attach the moves page to two SVGs. The host supplies a common class
// and the two panel classes code_panel and tl_panel, in that order.
// Works with inline SVG, wrapper elements and same-origin objects.
function panelRoot(panel) {
    if (panel?.contentDocument) return panel.contentDocument.documentElement;
    return panel?.matches('svg') ? panel : panel?.querySelector('svg');
}

// One definition per document. Inline panels share the host document,
// even if the first panel is unmounted. An mdBook object has its own.
function installMarkGlow(doc) {
    if (doc.getElementById('rv-mark-glow')) return;
    function svg(tag, attrs = {}) {
        const el = doc.createElementNS('http://www.w3.org/2000/svg', tag);
        for (const [key,value] of Object.entries(attrs)) el.setAttribute(key, value);
        return el;
    }
    // Even a single vertical stroke (zero bounding-box width) has
    // room to blur. Keep the original ink over one soft copy.
    const filter = svg('filter', {
        id: 'rv-mark-glow', filterUnits: 'userSpaceOnUse',
        x: '-50%', y: '-50%', width: '200%', height: '200%',
        'color-interpolation-filters': 'sRGB'
    });
    const merge = svg('feMerge');
    merge.append(svg('feMergeNode', {in: 'halo'}), svg('feMergeNode', {in: 'SourceGraphic'}));
    filter.append(svg('feGaussianBlur', {in: 'SourceGraphic', stdDeviation: 2, result: 'halo'}), merge);
    const defs = svg('defs');
    defs.append(filter);
    let root = doc.documentElement;
    if (doc.body) {
        root = svg('svg', {width: 0, height: 0, 'aria-hidden': true});
        root.style.cssText = 'position:absolute; top:0; left:0; pointer-events:none;';
        doc.body.append(root);
    }
    root.append(defs);
}

function helpers(classname) {
    const [left,right] = document.getElementsByClassName(classname);
    const source = panelRoot(left);
    const timeline = panelRoot(right);
    const code = source?.querySelector('#code');
    if (!code || timeline?.dataset.rvPanel !== 'timeline') return;
    // One listener set per pair, even on mdBook's combined print page.
    // React may replace just one panel or unmount while a tip is open.
    if (timeline.rvPair?.code === code) return timeline.rvPair.release;
    timeline.rvPair?.release();
    installMarkGlow(timeline.ownerDocument);
    const controller = new AbortController();
    const events = {signal: controller.signal};
    let active;
    // Even a pair with no fork can have a tooltip and source underlines.
    const dismiss = () => active?.();
    window.addEventListener('beforeprint', dismiss, events);
    const clearWays = followWays(timeline, events, dismiss);
    const release = () => {
        controller.abort();
        clearWays();
        dismiss();
        delete timeline.rvPair;
    };
    timeline.rvPair = {code, release};
    let tip = document.getElementById('svg_tooltip');
    if (!tip) {
        tip = document.createElement('div');
        tip.id = 'svg_tooltip';
        tip.style.cssText = 'position:absolute; padding:.6em .8em; border-radius:7px;' +
            'font:14px/1.4 system-ui,sans-serif; z-index:100; display:none;' +
            'max-width:min(360px,75vw); overflow-wrap:anywhere; pointer-events:none;' +
            'top:0; left:0; margin:0;';
        document.body.append(tip);
    }
    // A dot and its star or triangle form a single sign. Two
    // such signs can share a line and even a source range (*r += n).
    const dots = new Map();
    for (const dot of timeline.querySelectorAll('[data-rv-kind="dot"]')) {
        const line = dot.dataset.rvLine;
        if (!dots.has(line)) dots.set(line, []);
        dots.get(line).push(dot);
    }
    for (const mark of timeline.querySelectorAll('.tooltip-trigger')) {
        let rows = [], start;
        const highlight = hash => {
            if (!mark.classList.contains('fn-trigger')) return;
            for (const fn of code.querySelectorAll('.fn')) {
                if (fn.getAttribute('hash').split(' ').includes(mark.dataset.hash)) fn.dataset.hash = hash;
            }
        };
        function place(e) {
            const pos = placeTooltip(tip, mousePos(e,right), rows, dots.get(mark.dataset.rvLine));
            tip.style.transform = 'translate(' + pos.x + 'px,' + pos.y + 'px)';
        }
        mark.addEventListener('mouseenter', e => {
            // The shared tip and the glow must always belong to the same mark.
            tip.rvClear?.();
            tip.rvClear = active = clear;
            mark.classList.add('rv-hover');
            const data = JSON.parse(mark.dataset.rvDetails);
            start = Date.now();
            showClaims(tip,data);
            themeTooltip(tip,timeline);
            tip.style.display = 'block';
            highlight(mark.dataset.hash);
            rows = underlinePieces(code,data);
            place(e);
        }, events);
        mark.addEventListener('mousemove', place, events);
        mark.addEventListener('mouseleave', () => {
            if (active !== clear) return;
            clear();
            if (window.rvTelemetry && typeof window.rvTelemetry.tooltipHover === 'function') {
                window.rvTelemetry.tooltipHover(classname,mark,start,Date.now());
            }
        }, events);
        function clear() {
            active = null;
            delete tip.rvClear;
            mark.classList.remove('rv-hover');
            highlight(0);
            tip.style.display = 'none';
            tip.replaceChildren();
            code.querySelectorAll('.rv-pieces').forEach(g => g.remove());
            rows = [];
        }
    }
    return release;
}

// A bit denotes one way between control boundaries. Equal support
// means the same leg in every column. A pin can refine an earlier
// pin or replace a conflicting one. It never changes an edit answer.
function followWays(timeline, events, dismiss) {
    const panels = [];
    for (const group of timeline.querySelectorAll('g[data-rv-owner]')) {
        if (!group.querySelector('[data-rv-kind="fork"]')) continue;
        const marks = [];
        const choices = new Map();
        let all = 0n;
        for (const node of group.querySelectorAll('[data-rv-ways]')) {
            const mask = BigInt('0x' + node.dataset.rvWays);
            all |= mask;
            const item = {node, mask};
            if (node.dataset.rvKind === 'leg' && !choices.has(mask)) choices.set(mask, node);
            if (node.dataset.rvDrop === 'may') {
                item.drops = BigInt('0x' + node.dataset.rvDropWays);
                item.triangle = node.querySelector('.possible');
                const circle = node.querySelector('circle');
                const halo = circle.cloneNode(false);
                halo.setAttribute('r', '11');
                halo.setAttribute('fill', 'none');
                halo.setAttribute('stroke', 'var(--ink)');
                halo.setAttribute('stroke-width', '1.5');
                halo.setAttribute('pointer-events', 'none');
                halo.style.display = 'none';
                node.append(halo);
                item.halo = halo;
            }
            marks.push(item);
        }
        // Selecting an arm in the body says nothing about the way
        // into the loop or about a later visit leaving the test.
        // Keep those visits lit. A break belongs both to the body
        // and to the code reached after leaving. Its final ring
        // separates the two stretches, even on a single line.
        const ways = kind => {
            const side = group.querySelector('[data-rv-kind="' + kind + '"]');
            return side ? BigInt('0x' + side.dataset.rvWays) : 0n;
        };
        const skip = ways('leave');
        let back = ways('back'), breaks = 0n, resume;
        for (const {node, mask} of marks) {
            if (node.dataset.rvKind === 'continue') back |= mask;
            if (node.dataset.rvKind !== 'break') continue;
            breaks |= mask;
            resume = Number(node.lastElementChild.getAttribute('cy'));
        }
        const body = back | breaks, exits = skip | breaks;
        const pieces = [body, exits, all & ~(body | exits)];
        const parts = new Map();
        for (const item of marks) {
            const {node, mask} = item;
            item.part = pieces.find(w => (w & mask) === mask) ?? all;
            if (breaks && !(mask & ~exits)) {
                const box = node.getBBox();
                item.after = box.y + box.height / 2 > resume;
                if (item.after) item.part = exits;
            }
            if (choices.get(mask) === node) parts.set(mask, item);
        }
        const keep = leg => leg | (all & ~parts.get(leg).part);
        let fixed = [], hover;
        function withLeg(leg) {
            return leg ? [...fixed.filter(w => w & keep(leg)), leg] : fixed;
        }
        function paint(printing = false) {
            const pins = printing ? [] : withLeg(hover);
            const live = pins.reduce((a, w) => a & keep(w), all);
            // A selection allowing another iteration cannot rule out
            // an exit on a later visit. Preserve any independent choice
            // in the code after the loop.
            const later = live & back ? pins.filter(w => parts.get(w).after)
                .reduce((a, w) => a & keep(w), all) : live;
            for (const {node, mask, triangle, drops, halo, part, after} of marks) {
                const shown = after ? later : live;
                node.style.opacity = (mask & shown) ? '' : '.18';
                if (triangle) {
                    triangle.style.opacity = (drops & shown) ? '' : '.14';
                    const selected = shown & part;
                    halo.style.display = selected && (drops & selected) === selected ? '' : 'none';
                }
            }
            for (const [mask, leg] of choices) {
                // Browsers can print a focus frame around one leg. Keep
                // keyboard focus in place while the paper shows all ways.
                leg.style.outlineStyle = printing ? 'none' : '';
                leg.setAttribute('aria-pressed', String(fixed.includes(mask)));
            }
        }
        function reset() {
            fixed = [];
            hover = null;
            paint();
        }
        for (const {node, mask} of marks) {
            if (!choices.has(mask) || !node.classList.contains('tooltip-trigger')) continue;
            const enter = () => { hover = mask; paint(); };
            const leave = () => { hover = null; paint(); };
            const toggle = () => {
                fixed = fixed.includes(mask) ? fixed.filter(w => w !== mask) : withLeg(mask);
                leave();
            };
            node.addEventListener('mouseenter', enter, events);
            node.addEventListener('mouseleave', leave, events);
            node.addEventListener('click', toggle, events);
            if (choices.get(mask) !== node) continue;
            node.setAttribute('tabindex', '0');
            node.setAttribute('role', 'button');
            node.setAttribute('aria-label', 'Line ' + node.dataset.rvLine + '. ' + node.dataset.tooltipText);
            node.setAttribute('aria-pressed', 'false');
            node.addEventListener('focus', enter, events);
            node.addEventListener('blur', leave, events);
            node.addEventListener('keydown', e => {
                if (e.key !== 'Enter' && e.key !== ' ') return;
                e.preventDefault();
                toggle();
            }, events);
        }
        panels.push({paint, reset, release() {
            reset();
            for (const {halo} of marks) halo?.remove();
            for (const leg of choices.values()) {
                for (const key of ['tabindex', 'role', 'aria-label', 'aria-pressed']) leg.removeAttribute(key);
            }
        }});
    }
    if (panels.length) {
        const reset = () => { dismiss(); panels.forEach(p => p.reset()); };
        timeline.addEventListener('click', e => {
            if (!e.target.closest('.tooltip-trigger')) reset();
        }, events);
        const escape = e => { if (e.key === 'Escape') reset(); };
        document.addEventListener('keydown', escape, events);
        if (timeline.ownerDocument !== document) timeline.ownerDocument.addEventListener('keydown', escape, events);
        window.addEventListener('beforeprint', () => panels.forEach(p => p.paint(true)), events);
        window.addEventListener('afterprint', () => panels.forEach(p => p.paint()), events);
    }
    return () => panels.forEach(p => p.release());
}

function numberedPieces({pieces, items}) {
    // Number underlines only to distinguish the links of different
    // claims. An issue and a conflicting use in different iterations
    // can cite the same range twice. They share one underline.
    return items.some(item => new Set(item.pieces).size !== pieces.length);
}

function showClaims(tooltip, details) {
    const numbered = numberedPieces(details);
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
            badge.textContent = [...new Set(item.pieces)].join(', ');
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
function underlinePieces(code, details) {
    const {pieces} = details;
    const numbered = numberedPieces(details);
    const svg = (tag) => code.ownerDocument.createElementNS('http://www.w3.org/2000/svg', tag);
    const row = new Map();
    const annotations = svg('g');
    annotations.classList.add('rv-pieces');
    annotations.style.pointerEvents = 'none';
    for (const [i, ranges] of pieces.entries()) {
        for (const [n, from, to] of ranges) {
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
            let left = Math.min(a.x,b.x), right = Math.max(a.x,b.x);
            // In a mixed-direction token such as r#אב the last character
            // can end in the middle of the word. Cover the whole selection.
            if (/[^\x00-\x7f]/.test(text.textContent.slice(skip + from, skip + to))) {
                for (let k = skip + from; k < skip + to; k++) {
                    const box = text.getExtentOfChar(k);
                    left = Math.min(left,box.x);
                    right = Math.max(right,box.x + box.width);
                }
            }
            const line = svg('line');
            line.setAttribute('class', 'code emph');
            line.setAttribute('data-rv-piece', i + 1);
            line.setAttribute('x1', left);
            line.setAttribute('x2', right);
            annotations.append(line);
            let badge;
            // A second selection may start inside this one. Its
            // continuation must still identify which item it serves.
            if (numbered) {
                badge = svg('text');
                badge.style.cssText = 'fill: var(--rv-underline, currentColor); font: bold 10px sans-serif;';
                badge.textContent = i + 1;
                annotations.append(badge);
            }
            parts.push({line, badge, left, right, y: a.y});
        }
    }
    annotations.style.visibility = 'hidden';
    code.append(annotations);
    for (const {text,parts} of row.values()) arrangeKeys(text, parts);
    annotations.style.removeProperty('visibility');
    return [...row.values()];
}

function themeTooltip(tooltip, svg) {
    let view = svg.ownerDocument && svg.ownerDocument.defaultView;
    if (!view) return;
    let cs = view.getComputedStyle(svg);
    let v = (name, fallback) => cs.getPropertyValue(name).trim() || fallback;
    // The light theme has a translucent color. Give it an opaque
    // backing so a call sign cannot show through the sentence.
    const background = v('--rv-tooltip-bg', 'rgb(70, 70, 70)');
    tooltip.style.background = 'linear-gradient(' + background + ',' + background + '),rgb(70,70,70)';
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

function viewportOrigin(node) {
    const panel = node.ownerDocument !== document && node.ownerDocument.defaultView.frameElement;
    return panel ? panel.getBoundingClientRect() : {left:0,top:0};
}

// Use the row's actual height and the measured ends of each underline.
// In an object both are local to the SVG viewport, like a mouse event.
function protectedPieces(rows) {
    const ink = [], context = [];
    for (const {text,parts} of rows) {
        const origin = viewportOrigin(text);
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

function placeTooltip(tooltip, mouse, highlighted=[], dots=[]) {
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
    const signs = dots.map(dot => {
        const origin = viewportOrigin(dot);
        const rect = dot.getBoundingClientRect();
        // The geometry box omits the stroke and round caps.
        return {
            left: origin.left + rect.left - 3, right: origin.left + rect.right + 3,
            top: origin.top + rect.top - 3, bottom: origin.top + rect.bottom + 3
        };
    });
    const place = keep => besidePieces({x,y}, {left:margin,top:margin,right,bottom},
        {width,height}, keep, mouse);
    // Keep the surrounding expression and all its dots visible
    // where possible. On a crowded page the underlines come first.
    const pos = place(context.concat(signs)) || place(ink.concat(signs)) ||
        place(ink) || place(signs) || {x,y};
    return {x:pos.x+window.scrollX, y:pos.y+window.scrollY};
}
