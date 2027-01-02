#![allow(unused)]

fn replace(out: &mut String, left: String, right: String, first: bool) {
    *out = if first { left } else { right };
    println!("{out}");
}

fn replace_here(mut title: String, left: String, right: String, first: bool) {
    let out = &mut title;
    *out = match first {
        true => left,
        false => right,
    };
    println!("{title}");
}
