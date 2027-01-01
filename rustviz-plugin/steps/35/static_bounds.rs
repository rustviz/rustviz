#![allow(unused)]

struct S;

impl S {
    fn text<'a>() -> &'a str where 'static: 'a { "" }
    fn local<'a>(x: &'a u8) -> &'a u8 where 'static: 'a { x }
    fn forever<'a: 'static>(x: &'a str) -> &'static str { x }
}

fn free<'a>(x: &'a u8) -> &'a u8 where 'static: 'a { x }

fn uses(mut x: u8) {
    S::text();
    S::forever("a");
    let p = S::local(&x);
    let q = free(&x);
    let i = p;
    let j = q;
    x = 0;
}
