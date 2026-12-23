fn extension(file: &str) -> &str {
    match file.rfind('.') {
        Some(dot) => &file[dot + 1..],
        None => "",
    }
}

fn main() {
    let photo = String::from("beach.jpg");
    let kind = extension(&photo);
    println!("{} is a {} file", photo, kind);

    let readme = "README";
    if extension(readme).is_empty() {
        println!("{} has no extension", readme);
    }
}
