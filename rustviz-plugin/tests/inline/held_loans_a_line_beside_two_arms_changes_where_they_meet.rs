fn main() {
    let found = Some(String::from("abc"));
    let mut vr = vec!["-"];
    match found {
        Some(word) => {
            vr.push(word.as_str());
        }
        None => {
            println!("none");
        }
    }
    println!("-");
}
