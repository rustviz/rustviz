fn main() {
    let lines = vec![String::from("a=1"), String::from("oops")];
    let mut keys: Vec<&str> = Vec::new();
    for line in &lines {
        if let Some((key, _value)) = line.split_once('=') {
            keys.push(key);
        }
    }
    println!("{:?}", keys);
}
