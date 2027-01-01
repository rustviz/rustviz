#![allow(unused)]

struct Tag(u8);

fn fixed(x: &u8) -> &'static str { "fixed" }
fn consume(t: Tag) -> &'static str { "new" }
fn choose<'a>(p: &'a u8, n: u8) -> &'a u8 { p }

fn run(p: &u8, i: u8, t: Tag) {
    fixed(&i);
    consume(t);
    consume(Tag(i));
    choose(p, i);
    choose(p, i + 1);
}
