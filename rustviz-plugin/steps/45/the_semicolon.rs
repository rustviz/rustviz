fn wrap(text: String) -> String { text }

fn send(c: bool, s: String, t: String) {
    wrap(if c { format!("{s}") } else { t })
        ;
    println!("{s}");
}

fn later(c: bool, a: String, b: String) {
    {
        if c {
            format!("{a}");
        }
        format!("{b}")
    };
}

fn labels(c: bool, a: String) {
    if c { format!("{a}"); format!("{a}"); } else { format!("{a}"); }
    format!("{a}");
}

fn unneeded(c: bool, n: Option<i32>) {
    if c {
        n;
    }
    n;
}
