fn main() {
    let reply = String::from("  yes  ");
    let word = reply.trim();
    let open = true;

    if word == "no" || word == "n" {
        println!("See you later.");
    } else if word == "yes" && open {
        println!("Come in.");
    } else {
        println!("Please ask at the desk.");
    }
}
