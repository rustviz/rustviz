fn amount(line: &str) -> Result<i32, String> {
    let (_, number) = line.split_once(':').ok_or("no colon")?;
    number.trim().parse().map_err(|_| format!("bad amount in {line}"))
}

fn add_up(lines: &[&str], log: &mut Vec<String>) -> Result<i32, String> {
    let mut total = 0;
    for line in lines {
        let n = amount(line)?;
        log.push(format!("{n:+}"));
        total += n;
    }
    Ok(total)
}

fn main() {
    let mut log = Vec::new();
    let good = add_up(&["pay: 20", "bus: -3"], &mut log);
    let bad = add_up(&["pay: 1", "gift"], &mut log);
    println!("{good:?} {bad:?}");
    println!("{log:?}");
}
