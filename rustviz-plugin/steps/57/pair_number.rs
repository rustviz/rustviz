#![allow(unused)]

struct Pair(u8, u8);

impl Pair {
    fn number(pair: &Pair) -> &u8 {
        {
            let pair = 12;
        }
        return &pair.1;
    }
}

fn main() {
    let pair = Pair(2, 3);
    let n = Pair::number(&pair);
    println!("{n}");
    let both = pair;
}
