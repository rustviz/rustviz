fn total(v: Vec<i32>) -> i32 {
    let sum = v.iter().sum();
    sum
}

fn shout(s: String) {
    println!("{}!", s);
}

fn main() {
    total(vec![1, 2, 3]);
    shout(format!("{}", 4));
}
