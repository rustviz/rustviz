fn main() {
    let mut scores = vec![10, 20, 30];
    for (i, s) in scores.iter_mut().enumerate() {
        *s += i as i32;
    }
    let mut names = vec![String::from("x")];
    if let Some(first) = names.first_mut() {
        first.push('!');
    }
    let last = names.pop();
    println!("{:?} {:?} {:?}", scores, names, last);
}
