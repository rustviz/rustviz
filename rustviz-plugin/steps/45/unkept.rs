fn cover(ready: bool, title: String) {
    if ready {
        format!("Now showing {title}");
    } else {
        format!("Coming soon: {title}");
    }
    println!("{title}");
    format!("End of {title}");
}

fn last_copy(n: i32, book: String) {
    match n {
        0 => { book; }
        1 => { format!("{book}"); }
        _ => {}
    }
}
