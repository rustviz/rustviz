// Fixed error[E0502]: cannot borrow `readings` as mutable because it is also borrowed as immutable
fn main() {
    let mut readings = vec![3, 8];
    while readings.len() < 6 {
        let last = readings[readings.len() - 1];
        if last > 50 {
            println!("stopping at {last}");
            break;
        }
        readings.push(last * 2);
        println!("added after {last}");
    }
    println!("{readings:?}");
}
