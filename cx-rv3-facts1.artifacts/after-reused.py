"""CP69. Test both ways to identify the reused column on the same drawing.

The two relay rules require the absence of a direct binding. First pin
the actual earlier reading. On a private test copy remove just the direct
dot resolutions under test, then require the complete worker suite.
"""
import ast
from dataclasses import replace
import runpy
import sys
from pathlib import Path
import observe_case as tests
from observe_case import Body, Trial as OriginalTrial, pointer_targets

root = Path(__file__).parent
readings = dict(map(ast.literal_eval, (root/"reused-readings.txt").read_text().splitlines()))
assert len(readings) == 53


def formatter(test, prod):
    # CP67 put last use after return. The older recognizer requires
    # this syntax and correctly declines the new phrasing. Pin the
    # changed hovers first. Replay the old grammar as separate test
    # input on both triggers with the actual old bytes.
    old = (
        "When left is true, println! borrows holder immutably for formatting. When left is true, the immutable borrow of holder ends when the call in println! returns. This is the last direct use of the current reference in holder.",
        "When left is true, println! borrows holder immutably. When left is true, the immutable borrow of holder ends on return in println!. Last direct use of the current reference in holder.",
    )
    now = (
        "When left is true, this is the last direct use of the current reference in holder. When left is true, println! borrows holder immutably for formatting. The immutable borrow of holder ends when the call in println! returns.",
        "When left is true, last direct use of the current reference in holder. When left is true, println! borrows holder immutably. The immutable borrow of holder ends on return in println!.",
    )
    assert prod.events[9]["at"] == prod.events[11]["at"] == [1,8]
    assert prod.events[45]["at"] == [3,4]
    assert prod.events[9]["loan"] == prod.events[45]["loan"] is not None
    assert [i for i,m in enumerate(test.d.marks) if tuple(m.words)==now] == [112,143]
    assert not OriginalTrial.read(test).reasons[11]
    for t in (112,143):
        m = test.d.marks[t]
        test.d.marks[t] = replace(m, words=type(m.words)(old))
    print("rerun original mutations on CP67 formatter wording",flush=True)


class BothReadings(tests.Trial):
    def read(self):
        d = self.d
        case = d.name.removesuffix(".rs"), self.raw["body"], self.index
        if not hasattr(self, "b") and case in readings:
            point, local, answer = readings[case]
            prod = Body(d, self.raw, list(pointer_targets(d)))
            prod.prove()
            e = prod.events[self.index]
            assert e["at"] == point and e["place"]["local"] == local
            claims = [prod.conclusions[k] for k in prod.reasons[self.index]]
            assert claims == [answer], (case,claims)
            # The shared-column scope proof also requires the loan
            # receipt on the use dot, independently resolved here.
            partner = {("for_over_iterator_var",3,176):167,
                       ("same_name_bindings_1400",5,57):53}.get(case)
            items = list(answer[1])
            if partner is not None:
                cut, slot, end = readings[case[:2]+(partner,)]
                assert prod.events[partner]["at"] == cut
                assert prod.events[partner]["place"]["local"] == slot == local
                assert [prod.conclusions[k] for k in prod.reasons[partner]] == [end]
                items.extend(end[1])
            direct = {}
            for target, *_ in items:
                m = prod.by_target[target].m
                assert m.hit and len(d.declared[m.handle]) > 1
                assert (m.binding.body, m.binding.local) == (case[1],local)
                if m.role == "call":
                    assert direct[m.handle,m.line,m.lane] == m.binding
                    assert any(prod.by_target[t].m.role == "dot" and
                               prod.by_target[t].m.words == m.words for t,*_ in items)
                    continue
                assert m.role == "dot"
                assert prod.binding(m, m.handle) == m.binding
                direct[m.handle,m.line,m.lane] = m.binding
            assert direct
            for coord, binding in direct.items():
                assert d.dot_definitions.pop(coord) == binding
            if case[0] == "same_name_bindings_1400":
                # Without the linked definition the exact use still
                # identifies the local. Require that independent link.
                for h, binding in {(coord[0], k) for coord, k in direct.items()}:
                    token = binding.start, binding.stop
                    assert token in d.tokens[h]
                    assert any(t[:2] in d.tokens[h] and t[4] == prod.owner and
                               t[5:7] == token for t in d.hir["use"])
                    d.tokens[h] = d.tokens[h] - {token}
            if case == ("typed_loan_holders",15,11):
                formatter(self, prod)
            print("first reading", case, claims, flush=True)
        return super().read()


if __name__ == "__main__":
    stem = sys.argv[2]
    assert stem in ("reused-controls", "redeclarations-controls")
    tests.Trial = BothReadings
    runpy.run_path(str(root/"links-o"/(stem+".py")), run_name="__main__")
