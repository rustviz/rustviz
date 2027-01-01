#![allow(unused)]

fn pair<'a>(a: &'a str, b: &'a str) -> &'a str { a }

fn together(a: String, b: String) {
    let p = &a;
    let n = p.len();
    let view = (
        pair(
            (p.as_str()
            ),
            (&b
            )
        )
    );
    let first = a;
    let second = b;
}

fn before(a: String, mut b: String) {
    let r = (pair(&a, &b)
    ); b.push_str("!");
}

fn after(a: String, mut b: String) {
    let r = pair(&a, &b);
    (b.push_str("!")
    ); }
