# What the reader sees

## 26 December 2026, 01:45 UTC

Base `ed226315b`. Compare the same 4,706 main, 73 rare and 4,510 accepted generated pages in that order. The baseline includes the one notice for a macro-written body. The generated manifest excluded the same 14 compiler refusals as the previous drawing. Measurements here concern the final SVGs in Chromium with the shipping viewer. Counts of affected pages for different observations can overlap.

## Method

The runner in this directory opens each pair in Chromium using `scripts/chromium.mjs`, loads `rustviz-lib/src/helpers.js`, waits for fonts, and sizes the viewport to at least 800 by 600 and at least the two requested SVG dimensions at scale 1. Chromium 159.0.8154.112 in the task environment. Each check reads the resulting page using the browser's coordinate system. Faults change the live document and must fail the same test on an originally passing observation. See [how to run](README.md). `words` compares the original source, labels and multiset of complete captions, including item order and headings on each mark. The two positions of a line (main and side) are equivalent for this comparison.
