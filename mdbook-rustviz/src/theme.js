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

    // mdBook also renders a chapter at the book's front and on the
    // combined print page. Object URLs there need a different prefix.
    // Resolve both in an inert template, before either request starts.
    document.addEventListener('DOMContentLoaded', function () {
        document.querySelectorAll('template.rv-pair').forEach(function (template) {
            var panels = template.content;
            var figure = template.parentElement;
            var expected = template.getAttribute('data-rv-version');
            var objects = panels.querySelectorAll('object');
            var waiting = new Set(objects);
            var status = document.createElement('span');
            status.textContent = 'Loading both RustViz panels…';
            figure.insertBefore(status, template);
            function failed() {
                figure.textContent = 'RustViz couldn’t load both panels from this edition of the book.';
                figure.style.height = 'auto';
            }
            // A reader can have just one panel from yesterday's build
            // in cache. Require two matching assets before showing any ink.
            if (!expected || objects.length !== 2) return failed();
            objects.forEach(function (object, i) {
                object.style.visibility = 'hidden';
                if (typeof path_to_root === 'string') {
                    var file = object.getAttribute('data').replace(/^(?:\.\.\/)+/, '');
                    object.setAttribute('data', path_to_root + file);
                }
                object.addEventListener('error', failed);
                object.addEventListener('load', function () {
                    // file: readers may see only opaque local documents.
                    // The local folder must belong to a single build.
                    var root;
                    try {
                        root = object.contentDocument && object.contentDocument.documentElement;
                    } catch (e) {
                        if (location.protocol !== 'file:') return failed();
                    }
                    if (!root && location.protocol !== 'file:') return failed();
                    if (root && (root.localName !== 'svg' || root.querySelector('parsererror') ||
                            root.getAttribute('data-rv-version') !== expected ||
                            root.getAttribute('data-rv-panel') !== (i === 0 ? 'code' : 'timeline'))) {
                        return failed();
                    }
                    waiting.delete(object);
                    if (!waiting.size) {
                        status.remove();
                        objects.forEach(function (o) { o.style.removeProperty('visibility'); });
                    }
                });
            });
            template.replaceWith(panels);
        });
    });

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
