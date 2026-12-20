fn f(k: u8) {
    let o = Some(String::from("a"));
    match k {
        1 => {
            if let Some(s) = o {
                println!("{}", s);
            }
        }
        _ => {}
    }
}
fn main() { f(1); }
