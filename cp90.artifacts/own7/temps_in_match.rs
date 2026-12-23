struct Two {
    a: String,
    b: String,
}
fn temp() -> Two {
    Two { a: String::new(), b: String::new() }
}
fn main() {
    let g = match true {
        true => &temp(),
        false => {
            let _ = 123;
            &temp()
        }
    };
    println!("{}", g.a);
}
