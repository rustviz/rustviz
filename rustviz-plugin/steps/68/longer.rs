fn choose(a: String, b: String) {
    let mut best = &a;
    if b.len() > a.len() {
        best = &b;
    }
    read(best);
}

fn read(text: &String) {
    println!("{text}");
}
