#![allow(unused)]

fn separate(s: String, c: bool, n: usize) {
    let start = if c { 0 } else { n };
    let t = &s[start..];
    println!("{t}");
}

fn inline(s: String, c: bool, n: usize) {
    let t = &s[if c { 0 } else { n }..];
    println!("{t}");
}
