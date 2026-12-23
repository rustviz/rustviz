fn last_warning(lines: &[String]) -> Option<&String> {
    let mut last = None;
    for line in lines {
        if line.starts_with("warning") {
            last = Some(line);
        }
    }
    last
}

fn main() {
    let mut log = vec![
        String::from("start"),
        String::from("warning: disk almost full"),
        String::from("saved"),
    ];

    if let Some(line) = last_warning(&log) {
        println!("Last problem: {}", line);
    }

    log.push(String::from("warning: battery low"));
    let latest = last_warning(&log);
    println!("Latest: {:?}", latest);
}
