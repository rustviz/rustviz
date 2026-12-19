"""Recover the actual HIR call and the operand slots of a MIR call."""
from dataclasses import dataclass
from rv3_observe import only, READS


@dataclass
class Call:
    body: object
    result: int
    site: dict
    block: dict
    args: dict
    written: tuple | None
    function: str

    def argument(self, pos):
        if not self.written:
            return
        # HIR carries the receiver as argument zero for a method.
        return only(r for r in self.body.d.hir["argument"]
                    if r[4:7] == (self.body.owner,self.written[5],pos))

    def written_position(self, ordinal):
        """Map a MIR argument to the written number and arity.

        Check the HIR argument sequence against the MIR slots. In
        receiver syntax, the expression before the method is outside
        the numbered list. A UFCS call writes that argument explicitly.
        """
        app = self.written
        args = self.block["arguments"]
        sent = self.args.get(ordinal)
        if (not app or sent is None or app[-1] not in ("method", "call")
                or app[-2] != len(args) or not 1 <= ordinal <= len(args)
                or self.target() not in self.names() or self.block.get("call_source") != "Normal"
                or self.body.events[self.result].get("callable")):
            return
        e = self.body.events[sent]
        if e["k"] == "Move" and not e["move_out"]:
            return
        if not self.block.get("method"):
            arg = self.argument(ordinal - 1)
            if app[-1] == "call" and arg and list(arg[:2]) == args[ordinal - 1]["span"]:
                return ordinal, len(args)
            return
        # The checker for written positions was introduced with the
        # new captions. Older checkouts cannot prove this mapping.
        try:
            from rv3_positions import inputs
        except ModuleNotFoundError as error:
            if error.name != "rv3_positions":
                raise
            return
        position = (inputs(self) or {}).get(sent)
        if position and position[0] is not None and position[1] == self.argument(ordinal - 1):
            return position[0], len(args) - int(app[-1] == "method")

    def target(self):
        if not self.written:
            return
        a,z = self.written[6:8]
        return self.body.d.source[a:z].decode()

    def names(self):
        name = self.target()
        if not name:
            if (self.block.get("call_source") in ("OverloadedOperator","OverloadedIndex")
                    and self.block.get("method")):
                yield self.function
            return
        if self.written[-1] == "method":
            if name != self.function:
                return
            if self.written[-2] == 2:
                arg = self.argument(1)
                if arg and any(r[:5]==arg[:5] for r in self.body.d.hir["literal"]):
                    text = self.body.d.source[arg[0]:arg[1]].decode()
                    if text.isdecimal():
                        yield name+"("+text+")"
            yield name
        elif self.body.events[self.result].get("callable"):
            yield name
        elif name.split("::")[-1] == self.function:
            yield name
            if name != self.function:
                yield self.function


def logo(c,m):
    """Read the link from the visible function glyph back to its token."""
    if m.role!="fn" or not c.written or m.line!=c.written[8]:
        return False
    return (c.written[6:8] in c.body.d.tokens.get(m.handle,()) and
            m.symbols[0] in set(c.names()) | {c.target()})


def call(b, n):
    e = b.events[n]
    k = e["at"][0]
    block = b.blocks[k]
    j = only(b.peers(e["at"],"CallResult"))
    if j is None or block["end"] != e["at"] or not block.get("callee"):
        return
    result = b.events[j]
    if (result.get("op") != "Call" or result.get("callee") != block["callee"]
            or result["arity"] != len(block["arguments"]) or result["successor"] not in block["targets"]
            or b.blocks[result["successor"][0]]["cleanup"]):
        return
    operands = {}
    for m in b.peers(e["at"],READS):
        op = b.events[m]
        p = op["ordinal"]
        if op.get("op") != "Call" or p in operands or not 0 <= p <= result["arity"]:
            return
        operands[p] = m
    src = b.site(j)
    app = only(b.applications.get(tuple(src["span"]), ()))
    if app and not result.get("callable") and app[-2] != result["arity"]:
        app = None
    return Call(b,j,src,block,operands,app,block["callee"].split("::")[-1])
