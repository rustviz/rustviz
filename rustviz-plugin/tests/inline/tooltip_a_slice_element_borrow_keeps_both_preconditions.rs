fn f(v: &mut Vec<String>) {
    for e in v.iter_mut() { e.push('!'); }
    if let [x, ..] = v.as_slice() {
        println!("{x}");
    }
}
