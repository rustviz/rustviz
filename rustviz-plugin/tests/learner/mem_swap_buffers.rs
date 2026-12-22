fn main() {
    let mut current = vec![0; 3];
    let mut next = vec![1; 3];
    let mut round = 0;
    loop {
        for i in 0..3 {
            next[i] += current[i];
        }
        std::mem::swap(&mut current, &mut next);
        round += 1;
        if round == 4 {
            break;
        }
    }
    println!("{:?}", current);
}
