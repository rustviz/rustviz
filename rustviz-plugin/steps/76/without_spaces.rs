#![allow(unused)]

fn announce(title: &mut String) {
    let short = title.trim();
    println!("{short}");
    title.push('!');
}

fn label(title: &mut String) -> &str {
    title.trim()
}

fn original(title: &mut String) {
    let full = title.as_str();
    println!("{full}");
    title.push('.');
}
