#![allow(unused)]

fn tail(s: &String, yes: bool) -> String {
    return if yes {
        s.clone()
    } else {
        String::new()
    }
}

fn grouped(mut count: usize, more: bool) -> usize {
    if more { count += 1; }
    return (count)
}

fn after(mut text: String, add: bool) {
    if add { text.push('x'); }
    return println!("{text}")
}
