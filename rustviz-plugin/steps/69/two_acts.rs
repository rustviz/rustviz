fn hand_over(mut book: String) {
    let p = { let q = &mut book; q };
    p.push('!');
}

fn keep(mut book: String) {
    let p = { let q = &mut book; q };
}

fn set_title() {
    let mut p = "Rust";
    let q = "Rust in Action";
    p = (q
    ); }
