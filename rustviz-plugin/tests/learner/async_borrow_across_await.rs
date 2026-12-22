async fn greet(name: &str) -> String {
    let mut line = String::from("hello ");
    line.push_str(name);
    line
}

async fn greet_all(names: Vec<String>) -> usize {
    let mut total = 0;
    for name in &names {
        let line = greet(name).await;
        println!("{line}");
        total += line.len();
    }
    total
}

fn main() {
    let names = vec![String::from("Ana")];
    let future = greet_all(names);
    drop(future);
    println!("never polled");
}
