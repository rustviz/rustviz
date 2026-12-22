struct Team {
    red: Vec<i32>,
    blue: Vec<i32>,
}
fn main() {
    let mut t = Team { red: vec![1], blue: vec![2] };
    let red = t.red.len() > t.blue.len();
    let r = if red { t.red.first_mut() } else { t.blue.first_mut() };
    println!("turn");
    if let Some(x) = r {
        *x += 1;
    }
    println!("{:?} {:?}", t.red, t.blue);
}
