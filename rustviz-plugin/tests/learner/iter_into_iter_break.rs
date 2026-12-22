fn main() {
    let files = vec![String::from("a.txt"), String::from("b.rs"), String::from("c.md")];
    let mut found = None;
    for file in files {
        if file.ends_with(".rs") {
            found = Some(file);
            break;
        }
        println!("skip {file}");
    }
    if let Some(file) = &found {
        println!("found {file}");
    }
    println!("{}", found.is_some());
}
