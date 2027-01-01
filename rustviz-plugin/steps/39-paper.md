# What stays on the paper?

In [perhaps](21/perhaps.rs), click the right leg of `s` on
line 5. The ring round the hollow triangle tells you that
every selected way drops the String at this dot. The other
leg goes through `take`. A printout should show both legs
and just the hollow triangle. A frame round one leg would
pick a side for the reader.

## Claim and premises

Take the same bodies, omissions and checked pairs of panels
as in [38](38-ink.md). Use the supplied styles and
[helper](../../rustviz-lib/src/helpers.js) with inline panels
or same-origin objects. Assume the host window sends
`beforeprint` before taking the image and `afterprint` when
done. Take the image after the handlers have run and before
further interaction. Assume ordinary CSS treatment of
display, opacity and outlines. Keep the print layout fixed.

For any state reached by interacting with the pairs, the
paint contributed by RustViz to that image is the paint of
the same pairs freshly opened for printing. This is a
preservation claim about the visible marks in F. The full
inverse uses the key and the hovers on the electronic page.
A sheet cannot give the reader those hovers. Scaling, page
breaks and whether a host exposes all of a wide pair are
separate questions.

## Argument

The helper runs after delivery. It has no input to the
history, the instruction check, the answers to edits, the
account of omissions or the SVG check. Thus A through E
and the inverse on the delivered page carry over. For the
additional claim, account for every way the helper paints.

* A pair can have at most one active hover. On entry it
  clears the previous one. On exit only the current one
  can clear itself. Clearing hides and empties the common
  tip, removes the pair's source annotations and returns
  the function names it highlighted to their initial
  `data-hash` of zero. The print event calls this same
  operation for **every pair**, including those without
  a fork. Clearing several pairs sharing the tip leaves
  it empty in any order.
* On a branching timeline fix one function. Let `W` be
  the union of the checked supports on its marks. Every
  such support is nonempty. For a hollow triangle the
  support of the drop is nonempty and strictly smaller
  than that of its dot. At print time the helper uses `W`
  regardless of the pins and pointer. Thus each mark and
  each triangle has its original opacity, and no drop at
  a hollow triangle covers `W`. All extra rings are hidden.
  This argument works also when the dot belongs to just
  one arm. The insertion answers never change.
* For each leg support the helper makes one representative
  focusable. The browser itself can draw a focus outline,
  even when every mark already has the right opacity.
  Suppress the outline on exactly these representatives
  while printing. None of the button attributes controls
  paint in the supplied styles. The helper leaves focus
  and the stored pins in place. After printing, it lets
  the browser draw the outline again and paints from the
  current selection. The dismissed tip awaits a new entry.

Each attachment owns its handlers. Reattaching to the same
pair reuses them. Changing the source panel on a timeline
releases the old attachment first. Release aborts its listeners
and restores the presentation. Applying the argument pair by
pair gives the result for a book.

## Two checks in a browser

Run `rustviz html rustviz-plugin/steps/21/perhaps.rs -o perhaps.html`.
Print once on opening, then click as above and print again.
Repeat by tabbing to the same leg and pressing Enter. Compare
the two sides of the fork, the triangle and the space around
them with the first print. Back on screen check focus and
press Escape to clear the pin.

Repeat with [store_tracks](18/store_tracks.rs). Leave the
pointer on the star with a triangle on line 8 while opening
print preview, then try the function sign on the same row.
Check the source as well as the timeline. There should be
no underlines, function emphasis or caption from the pointer.
This second check would catch a handler installed only for
branching timelines.
