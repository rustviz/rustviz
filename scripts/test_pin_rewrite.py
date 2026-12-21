"""Run with python3 -m unittest discover -s scripts -p test_pin_rewrite.py."""

from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET


SCRIPTS = Path(__file__).resolve().parent


class PinRewriteTest(unittest.TestCase):
    def run_tool(self, old, new, source, *, line=1, fixture="fixture.svg"):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            for side, element in (("old", old), ("new", new)):
                (root / side).mkdir()
                svg = ET.Element("svg")
                for attributes in element:
                    ET.SubElement(svg, "g", attributes)
                ET.ElementTree(svg).write(root / side / "fixture.svg", encoding="utf-8")
            parity = subprocess.run([sys.executable, SCRIPTS / "clause-parity.py", "old", "new"],
                                    cwd=root, capture_output=True, text=True)
            self.assertIn(parity.returncode, (0, 1), parity.stderr)
            (root / "parity.tsv").write_text(parity.stdout, encoding="utf-8")
            assertions = root / "assertions.rs"
            assertions.write_bytes(source.encode())
            result = subprocess.run([sys.executable, SCRIPTS / "pin-rewrite.py", "parity.tsv",
                                     fixture, old[0]["data-rv-id"], "assertions.rs", str(line)],
                                    cwd=root, capture_output=True, text=True)
            self.assertEqual(assertions.read_bytes(), source.encode())
            return result

    def test_proposes_a_single_literal_edit(self):
        pairs = (
            ("dot", "r", "r@L8:dot:static_lend+static_die", "r@L8:dot:static_die+static_lend", 8, 8),
            ("dot", "x", "x@L8:dot:move", "x@L9:dot:move", 8, 9),
            ("arrow", "x", "x>y@L8:arrow:move", "x>y@L9:arrow:move", 8, 9),
            ("bracket", "r", "r@L8-10:bracket:shared", "r@L9-10:bracket:shared", 8, 9),
        )
        forms = ('lookup("{id}")', 'lookup(r#"{id}"#)', 'svg.contains("data-rv-id=\\"{xml}\\"")')
        for kind, column, before, after, old_row, new_row in pairs:
            old = pin(kind, column, before, old_row)
            new = pin(kind, column, after, new_row)
            if old_row == new_row:
                old["data-rv-event"] = "static_lend static_die"
                new["data-rv-event"] = "static_die static_lend"
            for form in forms:
                with self.subTest(kind=kind, id=before, form=form):
                    old_line = form.format(id=before, xml=before.replace(">", "&gt;"))
                    new_line = form.format(id=after, xml=after.replace(">", "&gt;"))
                    source = f"// Keep {before}\n    assert!({old_line});\n"
                    result = self.run_tool([old], [new], source, line=2)
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(result.stdout, f"--- a/assertions.rs\n+++ b/assertions.rs\n"
                                     f"@@ -1,2 +1,2 @@\n // Keep {before}\n"
                                     f"-    assert!({old_line});\n+    assert!({new_line});\n")

    def test_refuses_an_unproven_edit(self):
        before, after = "x@L8:dot:move", "x@L9:dot:move"
        old = pin("dot", "x", before, 8)
        new = pin("dot", "x", after, 9)
        literal = f'"{before}"'
        for kind, elements, source, line, fixture in (
            ("missing", [], literal, 1, "fixture.svg"),
            ("wording", [dict(new, **{"data-tooltip-text": "The value was copied."})], literal, 1, "fixture.svg"),
            ("ambiguous target", [new, pin("dot", "x", "x@L9:dot:move~2", 9)], literal, 1, "fixture.svg"),
            ("two literals", [new], f"lookup({literal}, {literal})", 1, "fixture.svg"),
            ("line comment", [new], f"// {literal}", 1, "fixture.svg"),
            ("nested block comment", [new], f"/* /* inner */\n{literal}\n*/", 2, "fixture.svg"),
            ("partial ID", [new], f'lookup("{before}~2")', 1, "fixture.svg"),
            ("wrong fixture", [new], f"lookup({literal})", 1, "other.svg"),
        ):
            with self.subTest(kind=kind):
                result = self.run_tool([old], elements, source + "\n", line=line, fixture=fixture)
                self.assertEqual(result.returncode, 2, result.stderr)
                self.assertEqual(result.stdout, "")


def pin(kind, column, element_id, row):
    return {
        "data-rv-kind": kind,
        "data-rv-var": column,
        "data-rv-id": element_id,
        "data-rv-line": str(row),
        "data-tooltip-text": "The value was moved.",
    }


if __name__ == "__main__":
    unittest.main()
