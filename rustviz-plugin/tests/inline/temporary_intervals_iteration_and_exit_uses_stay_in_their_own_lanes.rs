fn take(_: &String, _: i32) {}
fn use_each() {
    for n in [0, 1] {
        take(&String::new(), n);
    }
    take(&String::new(), 2);
}
