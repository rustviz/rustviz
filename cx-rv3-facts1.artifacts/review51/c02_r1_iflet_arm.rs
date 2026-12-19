fn main() {
    let o = Some(String::from("a"));
    let k = std::env::args().count();
    match k {
        1 => {
            if let Some(s) = o {
                println!("{}", s);
            }
        }
        _ => {}
    }
}
