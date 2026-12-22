fn announce(winner: String) {
    println!("winner: {winner}");
}

fn main() {
    let mut queue = vec![String::from("Eve"), String::from("Bo"), String::from("Dan")];
    announce(loop {
        match queue.pop() {
            Some(name) if name.len() == 2 => break name,
            Some(other) => println!("not {other}"),
            None => break String::from("nobody"),
        }
    });
    println!("{} waiting", queue.len());
}
