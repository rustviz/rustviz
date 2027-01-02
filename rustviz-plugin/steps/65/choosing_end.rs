#![allow(unused)]

fn separate(s: &str, n: u8) {
    let end = match n {
        0 => 1,
        _ => 2,
    };
    let t = &s[..end];
    println!("{t}");
}

fn inline(s: &str, n: u8) {
    let t = &s[..match n {
        0 => 1,
        _ => 2,
    }];
    println!("{t}");
}
