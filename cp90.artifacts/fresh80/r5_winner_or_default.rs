fn pick_winner(names: Vec<String>) -> Option<String> {
    names.into_iter().find(|name| name.starts_with('S'))
}

fn main() {
    let names = vec![String::from("Rosa"), String::from("Samir")];
    let winner = pick_winner(names);
    let fallback = String::from("nobody");

    let announced = match winner {
        Some(name) => name,
        None => fallback,
    };

    println!("The prize goes to {}", announced);
}
