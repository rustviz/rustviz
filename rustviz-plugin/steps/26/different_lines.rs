#![allow(unused)]

fn wrapped(flag: bool, mut title: String) {
    let r#name = &title;
    if (
        flag
    )
    {
        read(
            name,
        );
    }
    else
    {
        title.push_str(".");
    }
}

fn grouped(c: bool, mut x: String) {
    let r = &x;
    if c { read(r); } else { read(r); };
}

fn read(s: &String) {}
