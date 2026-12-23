fn swap(a: &mut Vec<String>, b: &mut Vec<String>) { std::mem::swap(a, b); }
fn f() {
    swap(&mut vec![String::new()], &mut vec![String::new()]);
    vec![String::from("lost")];
}
