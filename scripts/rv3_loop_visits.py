"""Reconstruct repetition from normal rustc successors, never from a caption decision."""
import re

_SITE = re.compile(r"bb(\d+)\[(\d+)\]")
_ARM = re.compile(r"\(bb(\d+)\[(\d+)\], bb(\d+)\[0\], (true|false)\)")


class Visits:
    def __init__(self, body):
        self.bb = body["blocks"]
        self.edges = {
            i: {j for j, _ in b["targets"]
                if j not in b.get("invalid", ()) and self.bb[j]["real"] and not self.bb[j]["cleanup"]}
            for i, b in enumerate(self.bb) if b["real"] and not b["cleanup"]
        }
        self.cache = {}

    def later(self, node):
        if node not in self.cache:
            found = set()
            work = list(self.edges.get(node, ()))
            while work:
                u = work.pop()
                if u not in found:
                    found.add(u)
                    work.extend(self.edges[u] - found)
            self.cache[node] = found
        return self.cache[node]

    def locations(self, witness):
        # A negative arm is a path the stroke excludes. Only its positive
        # counterpart must be in the same cycle as the stroke endpoints.
        points = [(int(a), int(b)) for a, b in _SITE.findall(witness.split(", avoid:")[0])]
        if witness.startswith("DrawnSpan {"):
            arms = _ARM.findall(witness)
            if not arms or len(arms) != witness.count("true)") + witness.count("false)"):
                return []
            for a, b, c, take in arms:
                i, j, k = map(int, (a, b, c))
                if i not in self.edges or self.bb[i]["end"] != [i, j] or k not in self.edges[i]:
                    return []
                if take == "true":
                    points.extend(((i, j), (k, 0)))
        elif witness.startswith("Edge(") and len(points) == 2:
            (i, j), (k, l) = points
            if (i, j + 1) != (k, l) and not (
                    i in self.edges and self.bb[i]["end"] == [i, j] and k in self.edges[i] and not l):
                return []
        elif not witness.startswith("Point(") or len(points) != 1:
            return []
        if any(i not in self.edges or j > self.bb[i]["end"][1]
               or i != 0 and i not in self.later(0) for i, j in points):
            return []
        return points

    def repeating(self, points, header=None):
        nodes = {i for i, _ in points}
        if header is not None:
            nodes.add(header)
        return bool(points) and all(nodes <= self.later(i) for i in nodes)

    def continuation(self, head, cut):
        # The part of the loop that can reach the header again.
        inside = {a for a in self.later(head) if head in self.later(a)}
        exits = {b for a in inside for b in self.edges[a] if b not in inside}
        if head not in inside or not exits or cut in inside or cut in self.later(cut):
            return False
        # Least fixed point rejects a bypass, another terminal, and
        # entering a cycle from which the point can be avoided forever.
        forced = {cut}
        while True:
            step = {a for a, succ in self.edges.items() if succ and succ <= forced} - forced
            if not step:
                return exits <= forced
            forced.update(step)


def pass_problem(graph, proof, strings, stats):
    each = any("each pass" in s for s in strings)
    cue = proof.get("cue")
    loop = cue.get("LoopPass") if isinstance(cue, dict) else None
    after = loop and any("After the loop, " in s for s in strings)
    if not each and not after:
        return
    points = graph.locations(proof["witness"])
    if not points:
        return "no executable visit"
    head = None
    if loop:
        m = _SITE.fullmatch(loop["header"])
        if not m or int(m[1]) not in graph.edges:
            return "no header"
        head = int(m[1])
    if each:
        stats["each pass"] += 1
        if not graph.repeating(points, head):
            return "operation cannot repeat"
    if after:
        stats["common continuation"] += 1
        if not graph.continuation(head, points[0][0]):
            return "not forced by normal exits"
