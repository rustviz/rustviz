#!/usr/bin/env python3
"""make_loops.py SEED COUNT DIRECTORY [mut]

Write one small edition-2024 Rust example per file. As with the other
generators, keep only programs accepted by the pinned compiler. Nothing
in the choice of programs depends on a RustViz result.
"""
import argparse
from bisect import bisect_right
from collections import Counter
import json
import os
from pathlib import Path
from random import Random
import subprocess
import tempfile


HELPERS = """\
fn read(book: &String) {}
fn change(book: &mut String) {}
fn take(ticket: String) {}
fn check(ticket: String) -> bool { false }
fn ready(book: &String) -> bool { true }
fn current(book: &String) -> &String { book }
fn select<'a>(first: &'a String, second: &'a String) -> &'a String { first }
fn compare(first: &String, second: &String) {}
"""


class Lesson:
    """A single top-level loop with a mixture of declarations and uses."""

    def __init__(self, rng, mutable):
        self.rng = rng
        self.mutable = mutable
        self.owners = ["first", "second"]
        self.lines = []
        self.indent = 1
        self.borrow = "&mut " if mutable else "&"
        self.reference_use = "change" if mutable else "read"
        self.number = 0

    def put(self, statement):
        self.lines.append("    " * self.indent + statement)

    def address(self):
        name = self.rng.choice(self.owners)
        if self.mutable or self.rng.randrange(3):
            return self.borrow + name
        return self.rng.choice([
            f"current(&{name})",
            "select(&first, &second)",
            "if choose { &first } else { &second }",
        ])

    def step(self):
        """Include difficult uses even where they would fail to compile."""
        name = self.rng.choice(self.owners)
        form = self.rng.randrange(12)
        if form < 3:
            self.put(f"{self.reference_use}(page);")
        elif form < 6:
            self.put(f"page = {self.address()};")
        elif form == 6:
            self.put(f"read(&{name});")
        elif form == 7:
            self.put(f"change(&mut {name});")
        elif form == 8:
            self.put(f"{name} = String::new();")
        elif form == 9:
            self.put(f"take({name});")
            if self.rng.randrange(4):
                self.put(f"{name} = String::new();")
        elif form == 10:
            self.number += 1
            saved = f"copy{self.number}"
            source = self.rng.choice(["page", self.borrow + "*page"])
            self.put(f"let {saved} = {source};")
            self.put(f"{self.reference_use}({saved});")
        elif self.mutable:
            self.put("page.push_str(\".\");")
        else:
            # The first result waits in a private place while
            # the second operand is evaluated.
            self.put("compare(current(page), if choose { &first } else { &second });")

    def block(self, jump=None):
        size = self.rng.randrange(3)
        local = self.rng.randrange(4) == 0
        if local:
            self.number += 1
            name = f"book{self.number}"
            self.put(f"let mut {name} = String::new();")
            self.owners.append(name)
            self.put(self.rng.choice([
                f"read(&{name});",
                f"page = {self.borrow}{name};",
                f"let title = &{name}; read(title);",
            ]))
        for _ in range(size):
            self.step()
        if jump:
            self.put(jump + ";")
        if local:
            self.owners.pop()

    def branch(self, jump, condition):
        if self.rng.randrange(3):
            self.put(f"if {condition} {{")
            self.indent += 1
            self.block(jump)
            self.indent -= 1
            if self.rng.randrange(4) == 0:
                self.put("} else {")
                self.indent += 1
                self.block()
                self.indent -= 1
            self.put("}")
        else:
            self.put(f"match {condition} {{")
            self.indent += 1
            direct = self.rng.randrange(2)
            for arm in ("true", "false"):
                self.put(f"{arm} => {{")
                self.indent += 1
                self.block(jump if (arm == "true") == direct else None)
                self.indent -= 1
                self.put("}")
            self.indent -= 1
            self.put("}")

    def make(self, form):
        self.put(f"let mut page = {self.address()};")
        if self.rng.randrange(4) == 0:
            self.step()
        plain = form.startswith("loop")
        moving = form == "while_moving_a_ticket"
        if plain:
            self.put("loop {")
        elif moving:
            self.put("while check(ticket) {")
        else:
            test = self.rng.choice([
                "open", "open", "ready(page)", "ready(&first)",
                "{ read(page); open }", "{ let copy = &second; ready(copy) }",
            ])
            self.put(f"while {test} {{")
        self.indent += 1
        if moving and self.rng.randrange(2):
            self.put("ticket = String::new();")
        for _ in range(self.rng.randrange(3)):
            self.step()
        if form.endswith("without_jumps"):
            self.branch(None, "choose")
        else:
            both = form.endswith("both_jumps") or moving
            if both or form.endswith("break"):
                self.branch("break", "finish")
            if both or form.endswith("continue"):
                self.branch("continue", "skip")
        if moving:
            self.put("ticket = String::new();")
        for _ in range(self.rng.randrange(3)):
            self.step()
        self.indent -= 1
        self.put("}")
        if not plain or form.endswith(("break", "both_jumps")):
            self.put(self.rng.choice([
                "read(page);", "take(first);", "read(&second);",
                f"{self.reference_use}(page);", "first = String::new();",
            ]))
        args = "mut first: String, mut second: String, open: bool, finish: bool, skip: bool, choose: bool"
        if moving:
            args += ", mut ticket: String"
        return "(" + args + ") {\n" + "\n".join(self.lines) + "\n}\n"

FORMS = [
    "while_without_jumps", "loop_without_jumps",
    "while_with_break", "loop_with_break",
    "while_with_continue", "loop_with_continue",
    "while_with_both_jumps", "loop_with_both_jumps",
    "while_moving_a_ticket",
]


def errors(folder, functions):
    """Associate compiler errors with the primary span in a function."""
    source = HELPERS
    starts = []
    for function in functions:
        starts.append(len(source.encode()))
        source += function
    path = folder / "books_in_loops.rs"
    path.write_text(source, encoding="utf-8")
    result = subprocess.run([
        os.environ.get("RUSTC", "rustc"), "--edition=2024", "--crate-type=lib",
        "--emit=metadata", "-A", "warnings", "--error-format=json",
        "--out-dir", folder, path,
    ], capture_output=True, text=True)
    failed = set()
    for line in result.stderr.splitlines():
        diagnostic = json.loads(line)
        if diagnostic["level"] != "error":
            continue
        if diagnostic["message"].startswith("aborting due to"):
            continue
        if not diagnostic.get("code"):
            raise RuntimeError(line)
        primary = [s for s in diagnostic["spans"] if s["is_primary"]]
        if not primary:
            raise RuntimeError(line)
        for span in primary:
            index = bisect_right(starts, span["byte_start"]) - 1
            if index < 0:
                raise RuntimeError(line)
            failed.add(index)
    if result.returncode != int(bool(failed)):
        raise RuntimeError(result.stderr)
    return failed


def generate(seed, count, destination, mutable):
    rng = Random(seed)
    examples = {name: [] for name in FORMS}
    quota = Counter(FORMS[i % len(FORMS)] for i in range(count))
    seen = set()
    considered = 0
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        while any(len(examples[k]) < n for k, n in quota.items()):
            active = [k for k, n in quota.items() if len(examples[k]) < n]
            candidates = []
            for _ in range(min(192, max(24, 3 * count))):
                form = rng.choice(active)
                body = Lesson(rng, mutable).make(form)
                if body in seen:
                    continue
                seen.add(body)
                name = f"{form}_{considered}"
                candidates.append((form, f"fn {name}{body}"))
                considered += 1
            if not candidates or considered > 2000 + count * 100:
                raise RuntimeError(f"too few valid programs in {active}")
            rejected = errors(directory, [text for _, text in candidates])
            for i, (form, text) in enumerate(candidates):
                if i not in rejected and len(examples[form]) < quota[form]:
                    examples[form].append(text)
        # Type errors in a rejected candidate can prevent borrow checking
        # the rest. Require a clean compiler run for every retained batch.
        kept = [program for group in examples.values() for program in group]
        for i in range(0, count, 128):
            part = kept[i:i+128]
            failed = errors(directory, part)
            if failed:
                raise RuntimeError(part[min(failed)])
    destination.mkdir(parents=True, exist_ok=True)
    if any(destination.glob("*.rs")):
        raise ValueError(f"choose an empty directory, found Rust programs in {destination}")
    for form, examples_of_form in examples.items():
        for n, example in enumerate(examples_of_form):
            path = destination / f"{form}_{n+1:04}.rs"
            path.write_text(HELPERS + "\n" + example, encoding="utf-8")
    print(f"rustc accepted all {count} selected programs from seed {seed} ({considered} candidates)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("seed", type=int)
    parser.add_argument("count", type=int)
    parser.add_argument("directory", type=Path)
    parser.add_argument("mode", nargs="?", choices=["shared", "mut"], default="shared")
    args = parser.parse_args()
    if args.count < 1:
        parser.error("COUNT must be positive")
    generate(args.seed, args.count, args.directory, args.mode == "mut")
