struct Pair(String, String);
fn f(p: Pair) {
    let job = move || {
        let _r = &p;
        drop(p.0);
    };
    job();
}
