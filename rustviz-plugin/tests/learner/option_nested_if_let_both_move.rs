fn main() {
    let first = Some(String::from("Ada"));
    let last: Option<String> = None;
    let full = if let Some(first) = first {
        if let Some(last) = last {
            format!("{first} {last}")
        } else {
            first
        }
    } else {
        String::from("anonymous")
    };
    println!("{full}");
}
