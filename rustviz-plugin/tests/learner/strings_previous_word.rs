fn main() {
    let line = String::from("so very very good");
    let mut previous = "";
    for word in line.split(' ') {
        if word == previous {
            continue;
        }
        println!("{word}");
        previous = word;
    }
}
