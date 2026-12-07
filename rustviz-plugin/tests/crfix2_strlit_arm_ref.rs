// CR16 (crfix2): as crfix2_strlit_arm, with the arms borrowing s.
fn main() {
    let s = String::from("a");
    let r = match s.as_str() { "a" => &s, _ => &s };
    println!("{}", r);
}
