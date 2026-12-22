"""Exercise the exit branch with actual line elements and independent drop facts."""
from types import SimpleNamespace as Record
import unittest
from xml.etree.ElementTree import Element, SubElement

from rv3_strokes import Cuts


class ReturnStub(unittest.TestCase):
    def setUp(self):
        b = Record(local=1, name="x")
        d = Record(axes={"1": 235}, leg=lambda mark: None, strokes=[], marks=[],
                   panel=Element("svg"), hir={"leave": [(140, 146, 4, 4, 3)]})

        def mark(role, key, lane="return", start=4, words=("", "")):
            return Record(role=role, id=key, handle="1", binding=b, column="x",
                          line=start, end=4, lane=lane, words=words)

        def rail(parent, coords, style):
            e = SubElement(parent, "line", {"class": "hollow", "data-hash": "1",
                                            "style": style + "; stroke-dasharray: none;"})
            e.attrib.update(zip(("x1", "y1", "x2", "y2"), map(str, coords)))
            return e

        dot = mark("dot", "target")
        d.marks.append(dot)
        end = SubElement(d.panel, "g", {"data-rv-id": dot.id})
        SubElement(end, "circle", cx="210", cy="335", r="5")
        column = SubElement(d.panel, "g")
        d.strokes.append((mark("line", "owner", "", 3, ("long", "short")), column))
        for i in (-1, 1):
            p, q = 210 + i * 1.75, 155 + i
            self.stroke = mark("branch_line", "edge" + str(i))
            entry = rail(d.panel, (235 + i, 139 + i, p, q), "pointer-events: none")
            d.strokes.append((self.stroke, entry))
            self.side = rail(column, (p, q, p, 335), "stroke-opacity: 1.0")
        place = dict(local=1, projection=[])
        self.drop = dict(at=[10, 0], place=place, cleanup=False, guard=None, glue=True)
        self.cut = dict(k="DropSite", place=place, drop_live=True, glue=True, absent=[],
                        arrivals=[dict(whole=True, absent=[])])
        store = dict(k="Assignment", place=dict(local=0, projection=[]))
        arg = dict(arg=True, needs_drop=True, copy_type=False)
        self.reader = Record(d=d, owner=3, site={(1, 0): (140, 146)},
                             ops={(1, 0): [store], (10, 0): [self.cut]},
                             edges={(1, 0): {(10, 0)}}, predict=lambda *_: "full",
                             r=dict(runtime=[self.drop], vars=[{}, arg]))

    def test_complete(self):
        self.assertEqual(Cuts.return_drop(self.reader, self.stroke), (10, 0))

    def test_missing_other_side(self):
        self.side.set("x2", "240")
        self.assertIsNone(Cuts.return_drop(self.reader, self.reader.d.strokes[1][0]))

    def test_conditional_drop(self):
        self.drop["guard"] = {"flag": 1}
        self.assertIsNone(Cuts.return_drop(self.reader, self.stroke))

    def test_not_whole(self):
        self.cut["arrivals"][0]["whole"] = False
        self.assertIsNone(Cuts.return_drop(self.reader, self.stroke))

    def test_split_path(self):
        self.reader.edges[(1, 0)].add((11, 0))
        self.assertIsNone(Cuts.return_drop(self.reader, self.stroke))


if __name__ == "__main__":
    unittest.main()
