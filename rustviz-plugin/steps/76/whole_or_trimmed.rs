#![allow(unused)]

fn whole(line: &mut String) -> &str {
    line.as_str()
}

fn trimmed(line: &mut String) -> &str {
    line.trim()
}

fn show(line: &mut String) {
    let message = line.trim();
    println!("{message}");
    line.push('.');
}
