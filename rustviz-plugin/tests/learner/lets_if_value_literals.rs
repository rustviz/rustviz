fn main() {
    let score = 7;
    let grade = if score > 5 {
        "pass"
    } else {
        "fail"
    };
    println!("{grade}");
}
