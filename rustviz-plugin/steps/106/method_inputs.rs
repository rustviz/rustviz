#![allow(unused)]

struct P { n: i32 }

impl P {
    fn two(&self, x: &str, y: &str) {}
    fn one(&self, x: &P) {}
}

fn methods(g: P, a: String) {
    g.two(&a, &a);
    P::two(&g, &a, &a);
    g.one(&g);
    P::one(&g, &g);
}

fn at_return(g: P, a: String) {
    let p = a.as_str();
    let q = a.as_str();
    g.two(p, q);
}

fn first<'a>(x: &'a str, y: &'a str) -> &'a str { x }

fn one_argument(mut s: String, a: String) {
    let p = first(&a, &a);
    s.push_str(p);
}

fn choose(g: P, m: bool, a: String, b: String) {
    g.two(if m { &a } else { &b }, &a);
}
