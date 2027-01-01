#![allow(unused)]

fn separate(s: String, c: bool) {
    let start = if c { 0 } else { 1 };
    let t = &s[start..2];
    println!("{t}");
}

fn inline(s: String, c: bool) {
    let start = if c { 0 } else { 1 };
    let t = &s[if c { 0 } else { 1 }..2];
    println!("{t}");
}

fn inclusive(s: &str, c: bool) {
    let t = &s[..=if c { 0 } else { 1 }];
}
