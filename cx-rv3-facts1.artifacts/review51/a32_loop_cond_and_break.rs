fn main() {
    let data = String::from("d");
    let mut n = 0;
    loop {
        n += 1;
        let tmp = String::from("t");
        if n == 3 {
            println!("{}", tmp);
        } else if n == 6 {
            drop(data);
            break;
        }
    }
}
