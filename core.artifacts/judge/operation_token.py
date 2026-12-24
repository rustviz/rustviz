"""Spelling of a MIR call from the raw call source and original bytes."""

import re

operators = {
    "Index::index": "[]",
    "IndexMut::index_mut": "[]",
    "Deref::deref": "*",
    "DerefMut::deref_mut": "*",
    "Add::add": "+",
    "Sub::sub": "-",
    "Mul::mul": "*",
    "Neg::neg": "-",
    "Div::div": "/",
    "Rem::rem": "%",
    "Not::not": "!",
    "BitAnd::bitand": "&",
    "BitOr::bitor": "|",
    "BitXor::bitxor": "^",
    "Shr::shr": ">>",
    "Shl::shl": "<<",
    "PartialEq::eq": "==",
    "PartialEq::ne": "!=",
    "PartialOrd::lt": "<",
    "PartialOrd::gt": ">",
    "PartialOrd::le": "<=",
    "PartialOrd::ge": ">=",
}
for name, sign in list(operators.items()):
    if sign in (
        "+",
        "-",
        "*",
        "/",
        "%",
        "&",
        "|",
        "^",
        ">>",
        "<<",
    ) and not name.startswith(("Neg::", "Deref")):
        trait, method = name.split("::")
        operators[trait + "Assign::" + method + "_assign"] = sign + "="
indirect = {"FnOnce::call_once", "FnMut::call_mut", "Fn::call"}


def sign(block, site, source):
    path = block.get("callee") or ""
    fn = "::".join(path.split("::")[-2:])
    a, b = site["callsite"]
    code = source[a:b].decode(errors="replace")
    kind = block.get("call_source")
    if site.get("macros"):
        # rustc reports inner expansions first. Only accept the outer
        # one, with an actual macro invocation in the callsite span.
        outer = site["macros"][-1][1].split("::")[-1]
        written = re.match(r"(?P<path>(?:::)?(?:[\w#]+::)*[\w#]+)\s*!", code)
        if written and written["path"].split("::")[-1].removeprefix("r#") == outer:
            return written["path"] + "!"
        return None
    if "Desugaring(RangeExpr)" in site["lowering"]:
        if "::RangeInclusive::" in path and path.endswith("::new") and "..=" in code:
            return "..="
        if "::Range::" in path and ".." in code and "..=" not in code:
            return ".."
        return None
    if (
        "Desugaring(ForLoop)" in site["lowering"]
        and fn in ("IntoIterator::into_iter", "Iterator::next")
        and re.match(r"for\b", code)
    ):
        return "the loop"
    if kind == "OverloadedOperator" and fn in operators:
        sign = operators[fn]
        if (
            (code.startswith("[") and code.endswith("]"))
            if sign == "[]"
            else sign in code
        ):
            return sign
    if (
        "Desugaring(QuestionMark)" in site["lowering"]
        and "?" in code
        and fn == "Try::branch"
    ):
        return "?"
    if (
        "Desugaring(Await)" in site["lowering"]
        and "await" in code
        and fn == "IntoFuture::into_future"
    ):
        return ".await"
    if (
        kind == "Normal"
        and (fn in indirect or not path)
        and "(" in code
        and ")" in code
    ):
        return "the call"
    return None
