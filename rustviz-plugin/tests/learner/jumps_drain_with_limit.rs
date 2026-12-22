fn main() {
    let mut inbox = vec![String::from("ad"), String::from("hello"), String::from("bye")];
    let mut saved: Vec<String> = Vec::new();
    while let Some(mail) = inbox.pop() {
        if mail == "ad" {
            continue;
        }
        if saved.len() == 1 {
            println!("full, dropping {mail}");
            break;
        }
        saved.push(mail);
    }
    println!("{saved:?} {}", inbox.len());
}
