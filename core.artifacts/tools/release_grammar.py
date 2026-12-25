"""The 110/111 grammar for copies of both independent readers.

Keep the original field and rule identifiers for the semantic checks,
and a distinct form number for counting the 93 published wordings.
Nothing here changes a verdict or removes a check.
"""

import re

# A form has a published number, the reader's category, and a pattern.
# Specific sources and projections must be recognized before a generic
# assignment, move, or type. F and LINES_PAT come from the reader.
rules = r"""
19.1 19.1 (?P<p>{F}) is assigned a raw pointer to (?P<n>{F})\. (?P<n2>{F}) isn't borrowed by it
24.3 24.3 The body of the closure passed to (?P<f>{F})
24.2 24.2 The body of the closure (?P<c>{F})
24.1 24.1 The body of the closure
24.4 24.4 (?P<c>{F}) captures (?P<s>{F}) by (?P<mut>immutable|mutable) reference
24.5 24.5 (?P<c>{F}) captures (?P<s>{F}) by value, so (?P<s2>{F}) moves into (?P<c2>{F})
24.6 24.6 (?P<c>{F}) captures (?P<s>{F}) by value, so (?P<s2>{F}) is copied into (?P<c2>{F})
1.5 1.4 (?P<x>{F}) owns an? (?P<T>{F}) that borrows (?P<s>{F})
7.6 7.6 The caller passes a (?P<T>mutable reference) as (?P<x>{F})
7.7 7.6 The caller moves an? (?P<T>{F}) into (?P<x>{F})
7.8 7.6 The caller copies an? (?P<T>{F}) into (?P<x>{F})
7.5 7.5 The result of (?P<f>{F}) is a temporary (?P<T>{F})
7.3 7.3 An? (?P<T>{F}) is returned to the caller
7.4 7.4 An? (?P<T>{F}) may be returned to the caller
7.9 7.1 (?P<f>{F}) moves an? (?P<T>{F}) into (?P<x>{F})
7.10 7.2 (?P<f>{F}) may move an? (?P<T>{F}) into (?P<x>{F})
7.11 7.3 (?P<f>{F}) moves an? (?P<T>{F}) to the caller
7.12 7.4 (?P<f>{F}) may move an? (?P<T>{F}) to the caller
7.13 7.1 (?P<x>{F}) is assigned (?:a|an) (?P<T>(?:immutable|mutable) reference) that borrows (?P<s>{F})
7.14 7.2 (?P<x>{F}) may be assigned (?:a|an) (?P<T>(?:immutable|mutable) reference) that borrows (?P<s>{F})
7.15 7.1 (?P<x>{F}) is assigned an (?P<T>immutable reference) to a string literal
7.16 7.2 (?P<x>{F}) may be assigned an (?P<T>immutable reference) to a string literal
11.1 11.3 (?P<x>{F}) is assigned an? (?P<T>{F}) through (?P<r>{F})
11.2 11.4 (?P<x>{F}) may be assigned an? (?P<T>{F}) through (?P<r>{F})
7.1 7.1 (?P<x>{F}) is assigned an? (?P<T>{F})
7.2 7.2 (?P<x>{F}) may be assigned an? (?P<T>{F})
8.1 8.3 (?P<x>{F}) moves (?:into (?P<f>{F})|to (?P<y>the caller))
8.2 8.4 (?P<x>{F}) may move (?:into (?P<f>{F})|to (?P<y>the caller))
9.1 9.3 (?P<x>{F}) is copied (?:into (?P<f>{F})|to (?P<y>the caller))
9.2 9.4 (?P<x>{F}) may be copied (?:into (?P<f>{F})|to (?P<y>the caller))
10.1 10.1 (?P<x>{F}) is read
10.2 10.2 (?P<x>{F}) may be read
12.9 12.1 (?P<s>{F}) is borrowed (?P<mut>immutably|mutably)
12.10 12.2 (?P<s>{F}) may be borrowed (?P<mut>immutably|mutably)
12.11 12.5 (?P<place>{F}) is reborrowed (?P<mut>immutably|mutably)
12.12 12.6 (?P<place>{F}) may be reborrowed (?P<mut>immutably|mutably)
15.1 15.1 The (?P<T>{F}) it owns is dropped here
15.2 15.2 If it does, the (?P<T>{F}) it owns is dropped
15.3 15.3 If it still owns an? (?P<T>{F}), that is dropped here
15.4 15.4 Its (?P<T>{F}) moved on (?P<lns>{LINES_PAT}), so it owns nothing to drop
15.5 15.4 (?P<s>{F}) moved on (?P<lns>{LINES_PAT}), so it owns nothing to drop
15.6 15.5 The (?P<T>{F}) that (?P<x>{F}) owned is dropped here
15.7 15.6 If it does, the (?P<T>{F}) that (?P<x>{F}) owned is dropped
15.8 15.7 If (?P<x>{F}) still owns an? (?P<T>{F}), that is dropped here
"""


# Function labels are not sentences. A sign has one written name per
# line. The full SVG check also compares them with the selected source
# tokens, catching a different legal name on the wrong sign.
names = r"""
    if kind in ("call", "fn"):
        signs=[]
        for line in s.splitlines():
            operators="* ! - + / % ^ & | << >> == != < <= >= > += -= *= /= %= ^= &= |= <<= >>= [] ? .await .. ..=".split()
            path=line.removesuffix("!").removeprefix("::").split("::")
            if not (line in operators or line=="the call" or
                    all(x.removeprefix("r#").isidentifier() for x in path) or
                    re.fullmatch(r"(?:[\w<>\[\]#:;&', ]+>::\w+|[\w:]+(?:(?:\([^()]*\))|(?:\.\w+)|(?:\[[^\]\n]+\]))+|\(.+\))",line)):
                return signs,line
            signs.append(Sentence("sign",None,{"f":line},line,""))
        return signs,""
"""


def apply(script, with_signs=False):
    text = script.decode()
    new = []
    mapping = {}
    for row in rules.strip().splitlines():
        form, category, pattern = row.split(" ", 2)
        assert form not in mapping
        mapping[form] = category
        new.append(f'    ("{form}", rf"{pattern}[.;]"),')
    a = text.index("WORDING_SPECS:")
    b = text.index("COMPILED_WORDINGS", a)
    header, body = text[a:b].split(" = [\n", 1)
    # Reuse every unchanged production directly from the independent
    # reader. A new category keeps a unique number for coverage.
    original = []
    for row in body.splitlines():
        match = re.match(r'    \("(\d+)\.(\d+)"', row)
        if match and int(match[1]) not in (7, 8, 9, 10, 11, 15, 19):
            original.append(
                row.replace(
                    "until it gets a new value", "until it is assigned a new value"
                )
            )
    combined = new + original
    assert len(combined) == len(set(row.split('"')[1] for row in combined)) == 93
    text = (
        text[:a]
        + header
        + " = [\n"
        + "\n".join(combined)
        + "\n]\n\n"
        + "READING = "
        + repr(mapping)
        + "\n\n"
        + text[b:]
    )
    text = text.replace('    if kind == "closure_frame":\n        return [], ""\n', "")
    text = re.sub(
        r"(^    sep: str.*$)",
        r'\1\n    form: str = ""',
        text,
        count=1,
        flags=re.MULTILINE,
    )
    before = """                    wid=wid,
                    prefix=active_prefix,
                    fields=mm.groupdict(),"""
    after = """                    wid=wid if mm.groupdict().get('y')=='the caller' else READING.get(wid,wid),
                    prefix=active_prefix,
                    fields={k:v for k,v in mm.groupdict().items() if v is not None},
                    form=wid,"""
    assert text.count(before) == 1
    text = text.replace(before, after)
    if with_signs:
        insert = text.index(
            '    if kind == "header":', text.index("def parse_tooltip(")
        )
        text = text[:insert] + names + text[insert:]
    return text.encode()
