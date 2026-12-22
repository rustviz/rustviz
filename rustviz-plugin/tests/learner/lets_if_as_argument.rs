fn announce(message: String) {
    println!("{message}");
}
fn main() {
    let winner = String::from("Ada");
    let score = 12;
    announce(if score > 10 {
        winner
    } else {
        String::from("nobody")
    });
    println!("score was {score}");
}
