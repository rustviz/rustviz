// Fixed error[E0499]: cannot borrow `log` as mutable more than once at a time
fn main() {
    let mut log: Vec<String> = Vec::new();
    let info = |log: &mut Vec<String>, text: &str| log.push(format!("info: {text}"));
    let warn = |log: &mut Vec<String>, text: &str| log.push(format!("WARN: {text}"));
    for temperature in [60, 95, 120] {
        if temperature > 90 {
            warn(&mut log, "too hot");
        } else {
            info(&mut log, "fine");
        }
    }
    println!("{} entries, last {:?}", log.len(), log.last());
}
