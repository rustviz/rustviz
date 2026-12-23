fn take(v: Vec<String>) { drop(v); }
fn f() {
    take(vec![String::from("He goes out of scope. Rust drops k." )]);
}
