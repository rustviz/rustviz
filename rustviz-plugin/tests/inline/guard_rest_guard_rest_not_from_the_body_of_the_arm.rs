fn close(n: i32, log: String) {
    match n {
        x if x > 3 => {
            drop(log);
        }
        _ => println!("{n}"),
    }
}

fn main() {
    close(2, String::from("log"));
}
