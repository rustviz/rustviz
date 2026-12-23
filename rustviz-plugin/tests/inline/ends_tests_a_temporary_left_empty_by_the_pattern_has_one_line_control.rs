fn res() -> Result<String, String> {
    Ok(String::from("r"))
}
fn main() {
    let n = 1;
    if n > 0 && let Ok(u) = res() {
        println!("{}", u);
    } else {
        println!("else");
    }
}
