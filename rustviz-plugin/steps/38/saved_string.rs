#![allow(unused)]

fn view(s: &String) -> &str { s.as_str() }

fn saved(mut text: String) {
    let p = &text;
    let v = p.as_str();
    let same = String::as_str(p);
    println!("{same} {v}");
    text.push_str("!");
}

fn read_again(mut p: &String) {
    let kept = p.as_str();
    let copy = p;
    println!("{kept}");
}
