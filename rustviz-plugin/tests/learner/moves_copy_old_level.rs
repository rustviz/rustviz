// Fixed error[E0506]: cannot assign to `level` because it is borrowed
fn main() {
    let mut level = 3;
    let before = level;
    for jump in [2, 0, 4] {
        if jump == 0 {
            println!("missed");
            continue;
        }
        level += jump;
    }
    if level > before {
        println!("climbed from {before} to {level}");
    }
}
