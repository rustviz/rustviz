fn main() {
    let rows = vec![Some(String::from("Ann")), None, Some(String::from("Bo"))];
    let mut names = Vec::new();
    for row in rows {
        let Some(name) = row else {
            println!("empty row");
            continue;
        };
        names.push(name);
    }
    println!("{names:?}");
}
