#!/usr/bin/env python3
"""Each of V2's conventions in rv3_route_v2.py, on a good drawing and on the
same drawing damaged by hand: the damage must bring the finding back.

    scripts/test_rv3_route_v2.py [--cache DIR]      (needs cargo-rv-plugin)
"""

import re
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rv3_route_corpus as corpus  # noqa: E402
from rv3_route_check import Machine, digest, inspect_program  # noqa: E402
from rv3_route_v2 import NAMES_PATH, explained, marks  # noqa: E402

CACHE = None
BUILD = corpus.plugin_build()


def load(name):
    source = (corpus.TESTS / (name + ".rs")).read_bytes()
    panel, bodies = corpus.rendered(source, CACHE, BUILD)
    rows = inspect_program(name, panel, bodies, digest(source))["rows"]
    return SimpleNamespace(svg=panel["timeline_panel"], rows=rows, source=source.decode().split("\n"),
                           bodies=bodies, machines={b["body"]: Machine(b) for b in bodies})


def element(svg, mark, change):
    """`svg` with `change` made in the start tag of the element `mark`."""
    tag = next(t for t in re.finditer(r"<[^>]*>", svg) if f'data-rv-id="{mark}"' in t[0])
    new = change(tag[0])
    assert new != tag[0], "the damage changes nothing"
    return svg[:tag.start()] + new + svg[tag.end():]


class Conventions(unittest.TestCase):
    def holds(self, name, start, end, convention, **damage):
        """The row `start` > `end` is right by `convention`, and is a
        finding once the drawing (`marks`: mark -> change of its tag), the
        `source` or the control flow (`straight`) is damaged."""
        page = load(name)
        rows = [r for r in page.rows if r["family"] in corpus.FINDINGS
                and (r["from"] or "").startswith(start) and (r["to"] or "").startswith(end)]
        rows = [r for r in rows if explained(r, marks(page.svg), page.machines, page.source) == convention]
        self.assertTrue(rows, f"{name}: no row {start} > {end} that is right by {convention}")
        svg, source = page.svg, page.source
        for mark, change in damage.get("marks", {}).items():
            svg = element(svg, mark, change)
        if "source" in damage:
            source = [re.sub(*damage["source"], line) for line in source]
            self.assertNotEqual(source, page.source)
        if damage.get("straight"):
            for m in page.machines.values():
                m.back = set()
        dots = marks(svg)
        for row in rows:
            self.assertIsNone(explained(row, dots, page.machines, source), f"{name}: the damage isn't seen")

    @staticmethod
    def attr(name, pattern, new):
        def change(tag):
            return re.sub(f'({name}=")([^"]*)', lambda m: m[1] + re.sub(pattern, new, m[2]), tag, count=1)
        return change

    def words(self, pattern, new=""):
        return self.attr("data-tooltip-text", pattern, new)

    def events(self, pattern, new):
        return self.attr("data-rv-event", pattern, new)

    def test_an_arms_event_on_the_line_must_name_the_arm(self):
        self.holds("basic_if", "x@L3:", "x@L9:", "arm-named",
                   marks={"x@L5:dot:duplicate+acquire": self.words("^When.*, x", "x")})
        self.holds("basic_if", "x@L5:", "x@L9:", "arm-named",
                   marks={"x@L5:dot:duplicate+acquire": self.words("^When.*, x", "x")})

    def test_when_a_call_returns_names_no_path(self):
        for text in ("The borrow ends when len returns.", "It ends when the call in println! returns.",
                     "x goes out of scope when the function returns."):
            self.assertFalse(NAMES_PATH.search(text), text)
        for text in ("When first returns None, x is free.", "When c is true, the borrow ends when len returns.",
                     "In the else arm, x is copied.", "With the second pattern, this copies x."):
            self.assertTrue(NAMES_PATH.search(text), text)

    def test_an_event_of_every_path_must_be_on_every_path(self):
        page = load("iflet_copy_ref_out_of_option")
        cut = {d.id: self.attr("data-rv-effect", r"bb\d+\[\d+\]", "") for d in marks(page.svg).values()
               if d.id.startswith("head@") and d.cuts and d.line not in (3, 10)}
        self.holds("iflet_copy_ref_out_of_option", "head@L3:", "head@L10:", "on-every-path", marks=cut)

    def test_a_dot_alone_must_have_no_line(self):
        name, mark = "alias_d_later", "d8.a@L12:dot:static_lend+static_reacquire+static_die"
        page = load(name)
        row = next(r for r in page.rows if r["family"] in corpus.FINDINGS and r["from"] == mark)
        dots = marks(page.svg)
        self.assertEqual(explained(row, dots, page.machines, page.source), "stands-alone")
        # A piece of line at each dot, with a gap between them.
        lines = "".join(f'<line data-hash="{dots[m].hash}" x1="{x}" x2="{x}" y1="{y + a}" y2="{y + b}"/>'
                        for m, (a, b) in ((mark, (0, 9)), (row["to"], (-9, 0))) for x, y in dots[m].points[:1])
        svg = page.svg.replace("</svg>", lines + "</svg>")
        row["reason"], row["from"] = "unconnected-neighbors", mark
        broken = marks(svg)
        broken[mark].events = {"static_lend"}
        self.assertIsNone(explained(row, broken, page.machines, page.source))

    def test_a_gap_needs_the_values_end(self):
        r = "r@L10:dot:static_lend+static_die+static_reacquire"
        # Its last use is said by the event and by the words. (`b` on a line
        # from above: a new reference alone would explain the gap.)
        page = load("borrow_end_two_lenders")
        row = next(x for x in page.rows if x["from"] == r and x["reason"] == "unconnected-neighbors")
        dots = marks(page.svg)
        self.assertEqual(explained(row, dots, page.machines, page.source), "value-gone")
        dots[r].events -= {"static_die"}
        self.assertEqual(explained(row, dots, page.machines, page.source), "value-gone")
        dots[r].words = "The immutable borrow of r ends when the call in println! returns."
        dots[row["to"]].above = True
        self.assertIsNone(explained(row, dots, page.machines, page.source))

    def test_a_gap_before_a_new_value_needs_a_reference(self):
        y = "y@L8:dot:static_borrow+acquire"
        self.holds("advanced_deref", "y@L7:", "y@L8:", "new-value", marks={y: self.events("acquire", "duplicate")})
        self.holds("advanced_deref", "y@L7:", "y@L8:", "new-value",
                   marks={y: self.events("acquire", "acquire owner_drop_at_reassign")})

    def test_a_staged_value_needs_its_staged_dot(self):
        self.holds("learner/jumps_break_with_value", "long@L10:dot:staged_init", "long@L14:", "staged-value",
                   marks={"long@L10:dot:staged_init": self.events("staged_init", "acquire")})

    def test_an_exits_stub_needs_its_event(self):
        self.holds("rv3_issues/1606_two_bindings_one_arm_dot", "v@L5:", "v@L5:", "exit-stub",
                   marks={"v@L5:dot:exit_path_drop": self.events("exit_path_drop", "static_lend")})

    def test_what_a_stub_leaves_out_must_name_its_path(self):
        name, x = "drop_exit_sites_1904", "replacement@b10_p2@"
        self.holds(name, x + "L37:", x + "L43:", "exit-stub",
                   marks={x + "L45:dot:move": self.words("^When quit is false, ")})
        # Nor may the line go on below the stub's dot.
        page = load(name)
        row = next(r for r in page.rows if r["from"].startswith(x + "L37:") and r["to"].startswith(x + "L43:"))
        dots = marks(page.svg)
        dots[row["to"]].below = True
        self.assertIsNone(explained(row, dots, page.machines, page.source))

    def test_a_failed_guards_way_must_be_drawn(self):
        name, way = "learner/match_guards_then_move", "password@L4-5:branch_line:full_privilege_gray"
        page = load(name)

        def wrong(rows, svg):
            return [r for r in rows if r["family"] in corpus.FINDINGS and (r["to"] or "").startswith("password@L6:")
                    and explained(r, marks(svg), page.machines, page.source) is None]
        self.assertEqual(wrong(page.rows, page.svg), [])
        svg = re.sub(r"<line [^>]*>", lambda t: "" if f'data-rv-id="{way}' in t[0] else t[0], page.svg)
        self.assertNotEqual(svg, page.svg)
        panel = {"timeline_panel": svg}
        rows = inspect_program(name, panel, page.bodies, "")["rows"]
        self.assertTrue(wrong(rows, svg), "the missing way isn't seen")

    def test_a_move_in_the_guarded_arm_excuses_no_gap(self):
        # `s` is moved and given back in the guard; the failed guard's way
        # to the next arm has a value and no line.
        page = load("rv3_issues/1805_guard_move_then_reassign")
        row = next(r for r in page.rows if r["reason"] == "unconnected-neighbors"
                   and r["from"].startswith("s@L4:") and r["to"].startswith("s@L5:"))
        dots = marks(page.svg)
        self.assertIsNone(explained(row, dots, page.machines, page.source))
        # Were the move on every way, the gap would be right.
        dots[row["from"]].leaves = {way["path"][0].split("~")[0] for way in row["proof"]["mir"]}
        self.assertEqual(explained(row, dots, page.machines, page.source), "value-gone")

    def test_one_stroke_must_join_the_two_circles(self):
        page = load("breakless_loop_return_1041")
        row = next(r for r in page.rows if r["reason"] == "unconnected-neighbors"
                   and r["from"] == r["to"] and r["from"].startswith("v@b4_p0@L21:"))
        dots = marks(page.svg)
        self.assertEqual(explained(row, dots, page.machines, page.source), "one-stroke")
        a = dots[row["from"]]
        a.strokes = [(p, ((p[0] + q[0]) / 2, (p[1] + q[1]) / 2)) for p, q in a.strokes]
        self.assertIsNone(explained(row, dots, page.machines, page.source))

    def test_a_stroke_down_is_no_way_back_up(self):
        page = load("ref_subpattern_copy_874")
        row = next(r for r in page.rows if r["reason"] == "unconnected-neighbors"
                   and r["from"].startswith("orr@L11:") and r["to"].startswith("orr@L10:"))
        self.assertIsNone(explained(row, marks(page.svg), page.machines, page.source))

    def test_a_dot_inside_a_hollow_line_does_not_stand_alone(self):
        page = load("learner/match_guards_then_move")
        self.assertFalse(marks(page.svg)["password@L6:dot:static_reacquire"].alone)

    def test_after_an_exit_needs_the_exit(self):
        leaves = r"\b(?:return|break)\b|\?"
        self.holds("rv3_issues/1712_two_letelse_one_line", "o@L1:", "o@L5:", "after-an-exit", source=(leaves, "stay"))
        self.holds("learner/threads_take_join_handle", "self.name@L10:", "self.name@L14:", "after-an-exit",
                   source=(leaves, "stay"))
        # The lane must end there, with the value's scope end.
        page = load("learner/threads_take_join_handle")
        row = next(r for r in page.rows if r["reason"] == "unconnected-neighbors"
                   and r["from"].startswith("self.name@L10:") and r["to"].startswith("self.name@L14:"))
        dots = marks(page.svg)
        del dots["self.name@L11:dot:owner_go_out_of_scope"]
        self.assertIsNone(explained(row, dots, page.machines, page.source))

    def test_one_drawn_pass_needs_a_loop(self):
        self.holds("while_body", "n@L9:", "n@L11:", "one-drawn-pass", straight=True)


if __name__ == "__main__":
    if "--cache" in sys.argv:
        at = sys.argv.index("--cache")
        CACHE = Path(sys.argv[at + 1])
        CACHE.mkdir(parents=True, exist_ok=True)
        del sys.argv[at:at + 2]
    unittest.main()
