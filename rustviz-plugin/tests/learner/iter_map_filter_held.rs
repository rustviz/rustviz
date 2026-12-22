fn main() {
    let mut temps = vec![12, 25, 31];
    let warm = temps.iter().filter(|t| **t > 20);
    let count = warm.count();
    let mut doubled = temps.iter().map(|t| t * 2);
    let first = doubled.next();
    let second = doubled.next();
    temps.push(count as i32);
    println!("{:?} {:?} {}", first, second, temps.len());
}
