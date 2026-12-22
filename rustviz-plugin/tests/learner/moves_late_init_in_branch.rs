fn main() {
    let level = 3;
    let title;
    if level > 2 {
        title = String::from("Dr");
        drop(title);
    }
    println!("{level}");
}
