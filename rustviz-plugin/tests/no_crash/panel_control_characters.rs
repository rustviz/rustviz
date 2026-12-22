// A form feed and a vertical tab are white space to rustc, but XML has no such characters.
fn main() {
    let name = String::from("Ada"); let kept = name;
    println!("{kept}");
}
