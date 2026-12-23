fn run(a: bool, mut v: Vec<String>) {
    for x in &mut v {
        if a {
            x.push('!');
            break;
        }
        std::hint::black_box(x);
    }
    drop(v);
}
