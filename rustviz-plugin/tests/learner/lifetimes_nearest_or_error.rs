fn choose<'a>(names: &'a [String], wanted: &str) -> Result<&'a String, String> {
    let mut nearest = None;
    for name in names {
        if name == wanted {
            return Ok(name);
        }
        if name.starts_with(wanted) {
            nearest = Some(name);
        }
    }
    nearest.ok_or_else(|| format!("no {wanted}"))
}
fn main() {
    let names = vec![String::from("anna"), String::from("bob")];
    println!("{:?}", choose(&names, "an"));
}
