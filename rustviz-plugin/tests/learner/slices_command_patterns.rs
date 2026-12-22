fn run(parts: &[&str], log: &mut Vec<String>) {
    match parts {
        ["add", name] => log.push(name.to_string()),
        ["rename", old, new] if old != new => {
            log.retain(|entry| entry != old);
            log.push(new.to_string());
        }
        [cmd, ..] => println!("unknown command {cmd}"),
        [] => println!("empty"),
    }
}

fn main() {
    let mut log = Vec::new();
    run(&["add", "milk"], &mut log);
    run(&["rename", "milk", "tea"], &mut log);
    println!("{log:?}");
}
