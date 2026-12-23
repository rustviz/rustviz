// Make the RustViz panels follow the book's theme.
//
// mdBook marks the current theme with a class on <html> (light, rust,
// coal, navy or ayu) and swaps it when the reader picks another. The
// panels are SVG documents inside <object>s, out of reach of the page's
// CSS, but each carries a colour palette per theme (see the plugin's
// themes.rs) selected by `data-rv-theme` on its root <svg>. So: copy the
// theme onto every panel once it has loaded, and again whenever the
// theme class changes. A panel this script can't reach (the book opened
// from file://) keeps the light palette, or navy if the system prefers
// dark.
//
// Injected once per chapter, like helpers.js: guard against running twice.
(function () {
    if (window.__rvTheme) return;
    window.__rvTheme = true;
    var THEMES = ['light', 'rust', 'coal', 'navy', 'ayu'];

    function bookTheme() {
        var cl = document.documentElement.classList;
        for (var i = 0; i < THEMES.length; i++) {
            if (cl.contains(THEMES[i])) return THEMES[i];
        }
        return null;
    }

    function isPanel(el) {
        return el && el.tagName === 'OBJECT' &&
            (el.classList.contains('code_panel') || el.classList.contains('tl_panel'));
    }

    function themePanel(obj, theme) {
        var root;
        try {
            root = obj.contentDocument && obj.contentDocument.documentElement;
        } catch (e) {
            return; // not same-origin
        }
        // Before it loads, an <object>'s document is an empty HTML one.
        if (!root || root.nodeName.toLowerCase() !== 'svg') return;
        if (theme) {
            if (root.getAttribute('data-rv-theme') !== theme) root.setAttribute('data-rv-theme', theme);
        } else {
            root.removeAttribute('data-rv-theme');
        }
    }

    // A figure's address leads from its chapter's folder. mdBook's print page
    // has all chapters in one page at the root, and rewrites links but not
    // <object>s: go by its own `path_to_root`.
    function find(obj) {
        if (typeof path_to_root !== 'string') return;
        var from = obj.getAttribute('data');
        var to = path_to_root + (from || '').replace(/^(\.\.\/)*/, '');
        if (from && from !== to) obj.setAttribute('data', to);
    }
    function findAll() {
        document.querySelectorAll('object.code_panel, object.tl_panel').forEach(find);
    }
    findAll();
    document.addEventListener('DOMContentLoaded', findAll);

    // Opened from disk, every file is a stranger to the others: the browser
    // keeps the panels' marks and their texts from this page. Say so, once,
    // where the figures promise more on hover.
    function fromDisk() {
        var panel = document.querySelector('object.tl_panel');
        if (!panel || panel.contentDocument || document.querySelector('.rv-from-disk')) return;
        var p = document.createElement('p');
        p.className = 'rv-note rv-from-disk';
        p.innerHTML = '<b>Note:</b> This page was opened from disk, where the browser doesn\u2019t let it show ' +
            'the explanations of its figures. They appear on hover when the book comes from a web server; ' +
            '<code>mdbook serve</code> in the book\u2019s folder starts one.';
        var figure = panel.closest('.vis_block') || panel;
        figure.parentNode.insertBefore(p, figure);
    }
    if (location.protocol === 'file:') window.addEventListener('load', fromDisk);

    // A figure is wider than the text's column, by up to 75px on each side, as
    // far as the page has them beside it (the sidebar takes and gives room).
    function room() {
        var column = document.querySelector('main');
        var page = column && column.parentElement;
        if (!page) return;
        var c = column.getBoundingClientRect(), p = page.getBoundingClientRect();
        var free = Math.min(c.left - p.left, p.left + page.clientWidth - c.right);
        var px = Math.max(0, Math.min(75, Math.floor(free) - 5));
        document.documentElement.style.setProperty('--rv-room', px + 'px');
    }
    function watchRoom() {
        room();
        var column = document.querySelector('main');
        if (column && window.ResizeObserver) new ResizeObserver(room).observe(column.parentElement);
        else window.addEventListener('resize', room);
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watchRoom);
    else watchRoom();

    var current = bookTheme();
    function themeAll() {
        document.querySelectorAll('object.code_panel, object.tl_panel').forEach(function (o) {
            themePanel(o, current);
        });
    }

    // Panels that finish loading later. `load` doesn't bubble, but a
    // capturing listener on the document still sees it.
    document.addEventListener('load', function (e) {
        if (isPanel(e.target)) themePanel(e.target, bookTheme());
    }, true);

    // Theme switches. Only act when the theme itself changed: other code
    // (mdBook's sidebar toggle, Font Awesome's own observer) also writes
    // <html class>, and restyling on every write can feed a loop.
    new MutationObserver(function () {
        var t = bookTheme();
        if (t === current) return;
        current = t;
        themeAll();
    }).observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });

    themeAll();
})();
