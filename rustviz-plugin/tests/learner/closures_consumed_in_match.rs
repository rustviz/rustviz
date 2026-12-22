fn main() {
    let letter = String::from("dear Ida");
    let send = || {
        let sent = letter;
        println!("sending {sent}");
        sent.len()
    };
    let weather = "sunny";
    let length = match weather {
        "storm" => 0,
        "rain" => send() + 1,
        _ => send(),
    };
    println!("{length}");
}
