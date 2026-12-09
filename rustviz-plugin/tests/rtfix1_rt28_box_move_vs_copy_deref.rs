fn main() {
    let mut b_num = Box::new(42i32);
    let n = *b_num;
    *b_num += 1;
    println!("n={}, b_num={}", n, b_num);

    let b_text = Box::new(String::from("heap"));
    let text = *b_text;
    let moved_box = b_num;
    println!("text={}, moved={}", text, moved_box);
}
