fn each_line(text: &str, visit: &mut dyn FnMut(&str)) {
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        visit(line);
    }
}

fn main() {
    let text = String::from("one\n\nthree");
    let mut count = 0;
    let mut joined = String::new();
    each_line(&text, &mut |_| count += 1);
    each_line(&text, &mut |line| {
        joined.push_str(line);
        joined.push('+');
    });
    println!("{count} lines: {joined}");
}
