fn main() {
    let mut current = Some(String::from("###"));
    while let Some(mut bar) = current.take() {
        println!("{bar}");
        bar.pop();
        if !bar.is_empty() {
            current = Some(bar);
        }
    }
    println!("{current:?}");
}
