#!/usr/bin/env python3
"""`left_by_exit`: which copies on an exit's mark end the value's way there.

The function is `fn f(c: bool, x: i32) -> i32 { if c { return x; } 0 }`:
bb0 tests c on line 2, bb1 copies x on line 2, bb2 goes on, bb3 returns.
"""

import unittest
from types import SimpleNamespace as N

from rv3_route_check import Machine, left_by_exit

X = {"local": 2, "projection": []}


def body(extra=(), lines=()):
    def block(i, end, targets, **more):
        return {"end": [i, end], "real": True, "cleanup": False, "targets": targets,
                "checked_targets": targets, "checked": True, **more}
    line = {"bb0[0]": 2, "bb0[1]": 2, "bb1[0]": 2, "bb1[1]": 2, "bb2[0]": 3, "bb2[1]": 3, "bb3[0]": 4}
    line.update(lines)
    return {
        "body": 0, "vars": [{"ty": "i32"}, {"ty": "bool"}, {"ty": "i32"}, {"ty": "bool"}], "loans": [],
        "blocks": [block(0, 1, [[2, 0], [1, 0]], switch=[["0", 2]], otherwise=1, invalid=[],
                         tested={"local": 3, "projection": []}),
                   block(1, 1, [[3, 0]]), block(2, 1, [[3, 0]]), block(3, 0, [])],
        "events": [{"at": [0, 0], "k": "Parameter", "place": X}, {"at": [1, 0], "k": "Copy", "place": X},
                   *({"at": list(at), "k": "Copy", "place": X} for at in extra)],
        "sites": {k: {"line": v} for k, v in line.items()}}


def left(event="exit_path_scope_end", **change):
    first = N(role="Copy", local=2, at=(1, 0), pos=(1, 0), dot=N(event=("duplicate", event)))
    second = N(role="parameter-sink", local=2, at=(3, 0), pos=(3, 0))
    return left_by_exit(Machine(body(**change)), first, second)


class LeftByExit(unittest.TestCase):
    def test_only_the_leaving_path_reads(self):
        self.assertEqual(left()["test"], "bb0[1]")

    def test_the_staying_path_reads_too(self):
        self.assertIsNone(left(extra=[(2, 0)], lines={"bb2[0]": 2}))

    def test_the_test_itself_reads(self):
        self.assertIsNone(left(extra=[(0, 0)]))

    def test_a_later_read_on_the_staying_path_does_not_matter(self):
        self.assertIsNotNone(left(extra=[(2, 0)]))

    def test_an_arm_that_goes_on_in_the_function(self):
        change = body()
        change["blocks"][1]["targets"] = change["blocks"][1]["checked_targets"] = [[2, 0]]
        first = N(role="Copy", local=2, at=(1, 0), pos=(1, 0), dot=N(event=("duplicate", "exit_path_scope_end")))
        second = N(role="parameter-sink", local=2, at=(3, 0), pos=(3, 0))
        self.assertIsNone(left_by_exit(Machine(change), first, second))

    def test_a_later_test_on_the_line_lets_a_path_stay(self):
        # `x + y?` on line 2: bb1 copies x, then tests y. bb4 leaves, bb5 goes on.
        change = body(lines={"bb4[0]": 2, "bb5[0]": 2, "bb5[1]": 3})
        blocks = change["blocks"]
        blocks[1].update(targets=[[4, 0], [5, 0]], checked_targets=[[4, 0], [5, 0]], switch=[["0", 4]],
                         otherwise=5, invalid=[], tested={"local": 3, "projection": []})
        for i, end in (4, 0), (5, 1):
            blocks.append({**blocks[2], "end": [i, end]})
        first = N(role="Copy", local=2, at=(1, 0), pos=(1, 0), dot=N(event=("duplicate", "exit_path_scope_end")))
        second = N(role="parameter-sink", local=2, at=(3, 0), pos=(3, 0))
        self.assertIsNone(left_by_exit(Machine(change), first, second))

    def test_an_ordinary_dot(self):
        self.assertIsNone(left(event="branch_join"))


if __name__ == "__main__":
    unittest.main()
