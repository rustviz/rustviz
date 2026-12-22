fn main() {
    let letter = String::from("To: Ida\nFrom: Bo\nHello!\nBye!");
    let mut lines = letter.lines();
    let mut headers = Vec::new();
    for header in lines.by_ref().take(2) {
        headers.push(header);
    }
    for line in lines {
        println!("body: {line}");
    }
    println!("{} headers, {} bytes", headers.len(), letter.len());
}
