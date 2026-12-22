fn from_cache(key: &str) -> Option<String> {
    if key == "a" { Some(String::from("cached")) } else { None }
}
fn main() {
    let key = String::from("b");
    let default = String::from("default");
    let value = from_cache(&key).or_else(|| Some(default)).filter(|v| !v.is_empty());
    let Some(value) = value else {
        println!("nothing for {key}");
        return;
    };
    println!("{key} = {value}");
}
