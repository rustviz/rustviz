fn main() {
    let mut batch = Vec::new();
    let mut sent = 0;
    for id in 1..6 {
        batch.push(format!("item {id}"));
        if batch.len() < 2 {
            continue;
        }
        let full = std::mem::take(&mut batch);
        sent += full.len();
        println!("sending {full:?}");
    }
    println!("{sent} sent, {} waiting", batch.len());
}
