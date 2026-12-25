//! The retained single-line source tests and their test-only formatter.
//! No generated hover depends on this helper.
/// Written code (a snippet of the student's source) on one line, as a
/// sentence quotes it: each run of whitespace becomes one space, and a run
/// that breaks a line next to a bracket or a dot goes (`&v\n    [0]` is
/// `&v[0]`, `Some(\n    s\n)` is `Some(s)`, `x\n    .len()` is `x.len()`),
/// so a pattern or an expression split over lines reads as it would on one
/// line (CR18). Whitespace inside a string literal is part of its value
/// and stays as written (`"a  b"`; bkfix3).
#[cfg(test)]
pub fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim().chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            match c {
                '\\' => {
                    if let Some(n) = chars.next() {
                        out.push(n);
                    }
                }
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        if c == '"' {
            // (A char literal `'"'` opens no string.)
            let char_lit = out.ends_with('\'') && chars.peek() == Some(&'\'');
            if !char_lit {
                in_str = true;
            }
            out.push(c);
            continue;
        }
        if !c.is_whitespace() {
            out.push(c);
            continue;
        }
        let mut breaks = c == '\n';
        while let Some(&n) = chars.peek().filter(|n| n.is_whitespace()) {
            breaks |= n == '\n';
            chars.next();
        }
        let prev = out.chars().last();
        let next = chars.peek().copied();
        let glued = breaks
            && (prev.is_some_and(|p| "([{.&*!".contains(p))
                || next.is_some_and(|n| ")]},;.?".contains(n))
                || next.is_some_and(|n| n == '[' || n == '(')
                    && prev.is_some_and(|p| p.is_alphanumeric() || "_)]".contains(p)));
        if !glued {
            out.push(' ');
        }
    }
    out
}

#[cfg(test)]
mod one_line_tests {
    use super::one_line;
    #[test]
    fn joins_written_line_breaks() {
        assert_eq!(one_line("&v\n        [0]"), "&v[0]");
        assert_eq!(one_line("Some(\n            s\n        )"), "Some(s)");
        assert_eq!(one_line("x\n    .len()"), "x.len()");
        assert_eq!(one_line("a  +\n  b"), "a + b");
        assert_eq!(one_line("Some(s) if s.len() > 3"), "Some(s) if s.len() > 3");
    }

    // bkfix3: a string literal's spaces are its value; code around it still
    // goes on one line.
    #[test]
    fn literal_whitespace_is_kept() {
        assert_eq!(one_line("s == \"a  b\""), "s == \"a  b\"");
        assert_eq!(one_line("x\n    .len()  +   1"), "x.len() + 1");
        assert_eq!(
            one_line("f(\"\\\"  \",   '\"',  y)"),
            "f(\"\\\"  \", '\"', y)"
        );
    }
}
