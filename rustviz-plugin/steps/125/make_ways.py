#!/usr/bin/env python3
"""make_ways.py SEED COUNT DIRECTORY [shared|mut] [short|long]

Random loops in which a jump leaves tests whose value is waiting.
The statements are those of steps/121/make_loops.py, and so is the
selection: keep what the pinned compiler accepts, ask nothing else.
A long program has 40 to 60 rows. Two of three statements there are
ordinary ones about Strings of their own, as in a student's program.
"""
import argparse
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "121"))
import make_loops as base

base.HELPERS += """\
fn find() -> Option<String> { None }
fn look(book: &String) -> Option<String> { None }
"""
base.FORMS = [f"{head}_{jumps}"
              for head in ("while", "loop", "while_let")
              for jumps in ("break", "continue", "both")]


class Ways(base.Lesson):
    long = False

    def step(self):
        if not self.long or self.rng.randrange(3) == 0:
            return super().step()
        # Each note lives in the block that declares it.
        mine = self.notes.setdefault((self.indent, self.depth), [])
        form = self.rng.randrange(4)
        if form == 0 or not mine:
            self.number += 1
            mine.append(f"note{self.number}")
            self.put(f"let mut {mine[-1]} = String::new();")
        elif form == 1:
            self.put(f"read(&{self.rng.choice(mine)});")
        elif form == 2:
            self.put(f"change(&mut {self.rng.choice(mine)});")
        else:
            self.put(f"take({mine.pop()});")

    def put(self, statement):
        # A brace opens or closes a block and with it the notes inside.
        if "{" in statement[-1:] or statement.startswith("}"):
            self.depth += 1
        super().put(statement)

    def call(self):
        return self.rng.choice(["find()", "find()", f"look(&{self.rng.choice(self.owners)})"])

    def inner(self, jump, depth):
        """The way to the jump: bare, below an if, or below one more test."""
        kind = self.rng.randrange(3 if depth < 2 else 2)
        if jump is None or kind == 0:
            self.block(jump)
        elif kind == 1:
            self.branch(jump, self.rng.choice(["finish", "skip", "choose"]))
            self.step()
        else:
            self.tested(jump, depth + 1)

    def tested(self, jump, depth=0):
        first = self.rng.randrange(2) == 0
        arms = [jump, None] if first else [None, jump]
        if self.rng.randrange(2):
            self.put(f"match {self.call()} {{")
            self.indent += 1
            for pattern, way in zip(("None", "_"), arms):
                self.put(f"{pattern} => {{")
                self.indent += 1
                self.inner(way, depth)
                self.indent -= 1
                self.put("}")
            self.indent -= 1
            self.put(self.rng.choice(["}", "};"]))
            return
        self.put(f"if let None = {self.call()} {{")
        self.indent += 1
        self.inner(arms[0], depth)
        self.indent -= 1
        if not first or self.rng.randrange(2):
            self.put("} else {")
            self.indent += 1
            self.inner(arms[1], depth)
            self.indent -= 1
        self.put("}")

    def plain(self, count):
        for _ in range(count):
            self.step()

    def write(self, form):
        size = (lambda: self.rng.randrange(6, 12)) if self.long else (lambda: self.rng.randrange(3))
        self.put(f"let mut page = {self.address()};")
        self.plain(size())
        if form.startswith("while_let"):
            self.put(f"while let None = {self.call()} {{")
        elif form.startswith("while"):
            self.put(f"while {self.rng.choice(['open', 'ready(page)', 'ready(&first)'])} {{")
        else:
            self.put("loop {")
        self.indent += 1
        self.plain(size())
        for jump in ("break", "continue"):
            if form.endswith((jump, "both")):
                self.tested(jump)
                self.plain(size())
        self.indent -= 1
        self.put("}")
        if not form.startswith("loop") or not form.endswith("continue"):
            self.plain(1 + size())

    def make(self, form):
        while True:
            self.lines, self.number, self.indent = [], 0, 1
            self.owners = ["first", "second"]
            self.notes, self.depth = {}, 0
            self.write(form)
            if not self.long or 38 <= len(self.lines) <= 58:
                break
        args = ", ".join(["mut first: String", "mut second: String"]
                         + [f"{n}: bool" for n in ("open", "finish", "skip", "choose")])
        return f"({args}) {{\n" + "\n".join(self.lines) + "\n}\n"


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("seed", type=int)
    p.add_argument("count", type=int)
    p.add_argument("directory", type=Path)
    p.add_argument("mode", nargs="?", choices=["shared", "mut"], default="shared")
    p.add_argument("length", nargs="?", choices=["short", "long"], default="short")
    a = p.parse_args()
    Ways.long = a.length == "long"
    base.Lesson = Ways
    base.generate(a.seed, a.count, a.directory, a.mode == "mut")
