use std::mem;

fn main() {
    let mut batch: Vec<i32> = Vec::new();
    let mut done = Vec::new();
    for n in 1..=5 {
        batch.push(n);
        if batch.len() == 2 {
            let full = mem::take(&mut batch);
            done.push(full);
        }
    }
    if !batch.is_empty() {
        done.push(batch);
    }
    println!("{:?}", done);
}
