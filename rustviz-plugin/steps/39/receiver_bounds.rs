#![allow(unused)]

struct Bridge;

impl<'long: 'middle, 'middle> Bridge {
    fn link<'out>(&'long self, v: &'out String) -> &'out String
    where 'middle: 'out {
        v
    }
}

fn both_paths(mut b: Bridge, mut s: String) {
    let via = b.link(&s);
    let direct = Bridge::link(&b, &s);
    println!("{via} {direct}");
    b = Bridge;
    s.push_str("!");
}
