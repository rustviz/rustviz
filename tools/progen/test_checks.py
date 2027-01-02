"""The collection runner reads only the supplied files, with no generation."""
import json
import subprocess
import unittest

import progen


class Reading(unittest.TestCase):
    copies = {"/tmp/a": "dir/a", "/tmp/b": "dir/b"}

    def report(self, *rows, status=0):
        lines = ["running 1 test", "unrelated diagnostic"]
        lines.extend("RV_CASE " + json.dumps(row) for row in rows)
        proc = subprocess.CompletedProcess(["corpus"], status, "", "\n".join(lines))
        return progen.parse_check_output(proc, self.copies, False)

    def test_passes_are_required_too(self):
        a = ["/tmp/a", False, None]
        b = ["/tmp/b", False, None]
        self.assertEqual(self.report(b, a), {})
        for rows in ([], [a], [a, a], [a, ["/tmp/b", True, None]], [a, b, ["/tmp/c", False, None]]):
            with self.subTest(rows=rows), self.assertRaises(RuntimeError):
                self.report(*rows)
        with self.assertRaises(RuntimeError):
            self.report(a, b, status=101)

    def test_findings_keep_names_and_multiline_diagnostics(self):
        panic = "drawing.rs:42: missing column"
        error = "/tmp/a: RustViz can't visualize this program yet (internal error at " + panic + "). Please report it."
        a = ["/tmp/a", False, error]
        b = ["/tmp/b", False, "incorrect mark\nexpected 2\nfound 1"]
        self.assertEqual(self.report(b, a, status=101), {
            "dir/a": [("crash", panic)],
            "dir/b": [("page", b[2])],
        })
        with self.assertRaises(RuntimeError):
            self.report(b, a)
        self.assertEqual(progen.signature("crash", panic), "drawing.rs:42")
        self.assertEqual(progen.signature("page", b[2]), "incorrect mark")
        self.assertEqual(progen.finding("a", "a: Visualization timed out")[0], "timeout")
        self.assertEqual(progen.finding("b", "b: bad output"), ("plugin-error", "bad output"))

    def test_one_key_per_check(self):
        keys = progen.program_keys([("page", "y"), ("page", "x"), ("crash", "a.rs:1")])
        self.assertEqual(keys, [("crash", "a.rs:1"), ("page", "x")])


if __name__ == "__main__":
    unittest.main()
