fn main() {
    let nickname: Option<String> = None;
    let full_name = String::from("Margaret");
    let mut used_fallback = false;
    let shown = nickname.unwrap_or_else(|| {
        used_fallback = true;
        full_name
    });
    println!("hello {shown}");
    if used_fallback {
        println!("no nickname set");
    }
}
