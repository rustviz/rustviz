fn main() {
    let key = String::from("open");
    let word = Some("shut");
    let found = match word {
        Some(w) if w == key => key,
        Some(w) => String::from(w),
        None => String::new(),
    };
    println!("{found}");
}
