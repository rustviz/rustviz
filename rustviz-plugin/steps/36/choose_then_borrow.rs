#![allow(unused)]

fn fresh<'a: 'b, 'b>() -> String { String::new() }

fn choose<'a: 'b, 'b>(n: u8, s: String) -> String {
    let answer;
    match n {
        0 => { answer = fresh(); }
        1 => { answer = s; }
        _ => { answer = String::from("ready"); }
    }
    answer
}

fn view(s: &String) -> &str { s }

fn display(n: u8, s: String) {
    let mut message = choose(n, s);
    let line = view(&message);
    println!("{line}");
    message.push_str("!");
}
