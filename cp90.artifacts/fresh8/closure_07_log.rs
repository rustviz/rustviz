fn repeat<F>(times: u32, mut action: F)
where
    F: FnMut(u32),
{
    for i in 0..times {
        action(i);
    }
}

fn main() {
    let mut log: Vec<String> = Vec::new();
    repeat(3, |i| {
        let line = format!("step {}", i);
        log.push(line);
    });

    let mut total = 0;
    repeat(5, |i| total += i);

    for line in &log {
        println!("{}", line);
    }
    println!("{} lines, total {}", log.len(), total);
}
