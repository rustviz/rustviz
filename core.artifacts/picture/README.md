# Measuring a rendered page

Use the existing output of `core.artifacts/tools/pages.py --checks`. Make a directory with three subdirectories (symlinks work) named `main`, `rare` and `generated`. They hold 4,706, 73 and 4,510 successful drawings. Each subdirectory has `sources.json` and `pages/*.json.gz`. No example executable is needed or invoked. The runner reads the drawings and checks each name against its manifest. It opens no source paths from the manifest.

Run from the repository root in the build allocation. For instance,

```sh
steve build --cpu 12 --mem 6 -- node core.artifacts/picture/run.mjs "$pages" "$out" keys
```

Pass one or more check names. For a smaller control set, use `RV_FOCUS=1` with a single `focus` subdirectory. Use `RV_BASE="$original"` with the `words` check for the original three directories. Use a fresh output directory per comparison. The runner writes the counts by set to `summary.json`, and every finding to `failures.jsonl`. A finding, a missed mutation or an unfinished page is an error.

Each tab gets both real SVGs at their requested size, the shipping helpers and the browser's fonts. Viewports start at 800 by 600 CSS pixels and grow to fit each page. The default scale and device scale factor are 1. Use `RV_SCALE` for an additional scaled pass. A check can request evidence from the compiler records stored beside the SVGs. Mutations edit the live DOM and have to turn a passing observation into a failing one. They are undone immediately, before inspecting the next mark.

The `tooltip` check finds a real hit on each interactive mark before invoking its hover handlers. It also tries each side of a dot. For a denser control run, `RV_DENSE=1` visits every reachable integer position in each dot. `headings` checks the choice of loop against the brace and can report upstream findings. It is useful as a separate run.

For reference strands, the checked drawing now contains `checks.passes`, the occurrences of a body's points and edges before contracting source rows. The page exports this data for bodies with lines or reference strands. The `strands` check validates each edge against the rustc witnesses in the page, follows the intervals that contribute to a caption and samples the ink in Chromium. For a before measurement on older drawings only, set `RV_PASSES` to a set of drawings of the identical inputs from a version exporting this information. The runner takes only the occurrence graph from that second set.

For a drop beside a departure use `exits`. It needs the arm groups in the compiler witnesses, the marked scope and transfer events and the browser's own paths and pointer result. The controls in [exits.rs](controls/exits.rs) include a move on the other arm and a replacement on the path that continues. The Rust geometry reader follows the stroke to its particular circle, including when that circle shares a pointer group with the original dot.

For a path crossing another path use `crossings`. It traces the strokes and inlets, including both sides of a hollow line. At a proper intersection there should be a small gap in one stroke, including its pointer target. [crossing.rs](controls/crossing.rs) exercises two independent decisions.

Run `endpoints` separately for the evidence discussed in [the core handoff](for-the-core.md). The test compares the endpoint in each displayed short-loan explanation with the possibility of a normal return from that operation on the path concerned. A divergence in the body of a called function alone does not establish that the caller has no normal successor.

Use `sides` and `points` together. The first compares the visible left-to-right order of simultaneous strokes and follows decisions across rows and between shapes. The second checks dot order on the same row. A shared site on different inputs may still be drawn twice. The controls cover [three views of a fork](controls/sides.rs), [two dots after a guard](controls/rowdots.rs) and [successive arms using different fields](controls/successive.rs).

Use `detached` to check for ink at a later use of the same binding, including [two ways to copy](controls/meeting.rs). This check also reports when the input itself ends early, as in [detached.rs](controls/detached.rs). Its extra observations of isolated scope marks are counts only. See [the core handoff](for-the-core.md).

Use `spelling` to compare the ink of a whole variable described in a hover item with the ink of its name inside the corresponding underlines in the same body. [hygiene.rs](controls/hygiene.rs) holds the names fixed and interchanges the two roles. This check uses the per-item evidence in the compiler report and actual pointer helpers. See [the core handoff](for-the-core.md).

Use `frames` to compare each closure's expression with the marks surrounding it, including complete outlines, arrows crossing through from other bodies, sibling and nested frames, and reachable sides. [frames.rs](controls/frames.rs) and [borders.rs](controls/borders.rs) include siblings on one line and a child ending earlier than the enclosing frame.

`chains` compares two different active claims meeting on a binding, including the inlets of strokes that continue through other rows. It checks both sides of each contact against the directed paths in the compiler report. [chains.rs](controls/chains.rs) compares alternatives and successive uses.

`survivors` compares the normal incoming paths and actual elaborated drops at the same cleanup against the visible signs as a group. [survivors.rs](controls/survivors.rs) includes whole, partial and empty outcomes. Some discrepancies need the core to request a different answer. See [for-the-core.md](for-the-core.md).

`choices` checks whether two definite bullets under the same heading can both occur on one compiler path. It records the source numbers separately. See [choices.rs](controls/choices.rs). The open cases are [with the core](for-the-core.md).

`releases` looks for an explained end to a named loan with an explicit visible release, including an end at creation. See [unused.rs](controls/unused.rs). The open cases are [with the core](for-the-core.md).

`delivery` compares a named borrow on an arrow with its unique receipt at the compiler destination, including adjustments of a reference. See [delivery.rs](controls/delivery.rs). The open cases are [with the core](for-the-core.md).

`referents` checks writes and old-value signs against their side of a reference column, including the part of the head closest to the binding. [referent.rs](controls/referent.rs), [slot.rs](controls/slot.rs) and [turns.rs](controls/turns.rs) include direct, indirect and combined assignments. `terminals` checks the meeting of each line ending on its own marked row with the actual dot. It measures both sides of a hollow stroke. [finish.rs](controls/finish.rs) keeps the last use of the reference distinct from its return on the same row.

`lenders` opens release items, including those with a time qualifier, and compares the possible paths between each pair of compiler loan origins. [lenders.rs](controls/lenders.rs) swaps two lenders in one arm and has a control with both orders the same.
