fn main() {
    let mut line = String::new();
    let mut count = 0;
    loop {
        count += 1;
        if count > 3 {
            break;
        }
        line.push('*');
    }
    println!("{line}");
}
