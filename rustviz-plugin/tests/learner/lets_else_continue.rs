fn main() {
    let lines = vec!["a=1", "oops", "b=2"];
    let mut names = Vec::new();
    for line in lines {
        let Some((key, value)) = line.split_once('=') else {
            println!("skip {line}");
            continue;
        };
        let name = String::from(key);
        if value == "2" {
            names.push(name);
            break;
        }
        println!("{name} is {value}");
    }
    println!("{names:?}");
}
