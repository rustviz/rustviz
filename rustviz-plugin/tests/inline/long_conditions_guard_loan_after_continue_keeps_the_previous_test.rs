enum Message {Text(String),Pair(String,String)}
pub fn f(v: Vec<String>, s: String) {
    for e in v {
        if s.len() > 1 { continue; }
        let packet = Box::new(if e.len()>2 { Message::Text(e) } else { Message::Pair(e,String::new()) });
        match *packet {
            Message::Text(item) if !item.is_empty() => drop(item),
            Message::Pair(ref item, _) => println!("{item}"),
            _ => (),
        }
    }
}
