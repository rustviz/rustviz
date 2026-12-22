fn main() {
    let first = Some(String::from("Ada"));
    let last: Option<String> = None;
    if let Some(first) = first {
        if let Some(last) = last {
            println!("{first} {last}");
        }
    }
}
