fn show(s: &String) {}

// Keep the first address when best gets a second one.
fn first_kept(c: bool, a: String, mut b: String) {
    let mut best = &a;
    let first = best;
    if c {
        best = &b;
    }
    show(best);
    b.push('!');
    let n = 1;
}

fn independent(change: bool, edit: bool, a: String, mut b: String) {
    let mut best = &a;
    let first = best;
    if change {
        best = &b;
    }
    show(best);
    if edit {
        b.push('!');
    }
    let n = 1;
}

fn by_number(choice: u8, a: String, mut b: String, c: String) {
    let mut best = &a;
    let first = best;
    match choice {
        0 => best = &b,
        1 => best = &c,
        _ => {}
    }
    show(best);
    b.push('!');
    let n = 1;
}
