// Fixed error[E0716]: temporary value dropped while borrowed
fn load() -> Vec<String> {
    vec![String::from("Oslo;4"), String::from("Rome")]
}

fn main() {
    let rows = load();
    let Some(first) = rows.first() else {
        println!("nothing loaded");
        return;
    };
    match first.split_once(';') {
        Some((city, degrees)) => println!("{city} has {degrees}"),
        None => println!("no value in {first}"),
    }
    println!("{} rows", rows.len());
}
