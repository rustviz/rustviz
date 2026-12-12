fn main() {
    let lines = vec![String::from("a=1"), String::from("oops"), String::from("b=2")];
    let mut keys: Vec<&str> = Vec::new();
    let mut bad: Vec<String> = Vec::new();
    for line in &lines {
        let Some((key, _value)) = line.split_once('=') else {
            bad.push(line.clone());
            continue;
        };
        keys.push(key);
    }
    println!("{:?} {:?}", keys, bad);
}
