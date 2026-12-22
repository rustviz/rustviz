fn main() {
    let title = String::from("  the hobbit ");
    let loud = true;
    if loud {
        let title = title.trim().to_uppercase();
        println!("{title}");
    } else {
        let title = title;
        println!("quiet {title}");
        return;
    }
    let title = title.len();
    println!("{title}");
}
