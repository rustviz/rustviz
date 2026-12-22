fn main() {
    let path = String::from("temp.txt");
    let mut cleanup = Some(move || {
        println!("deleting {path}");
        drop(path);
    });
    for round in 1..=3 {
        println!("round {round}");
        if round < 2 {
            continue;
        }
        if let Some(clean) = cleanup.take() {
            clean();
        }
    }
    println!("{}", cleanup.is_none());
}
