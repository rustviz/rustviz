fn main() {
    let names = vec![String::from("Bo"), String::from("Cy")];
    let mut best: Option<String> = None;
    for name in names {
        best = match best {
            None => Some(name),
            keep => keep,
        };
    }
    println!("{best:?}");
}
