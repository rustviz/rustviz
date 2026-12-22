fn main() {
    let name = String::from("outer");
    let count = 1;
    {
        let name = name.clone() + " copy";
        let count = count + 1;
        println!("{name} {count}");
    }
    if count == 1 {
        let name = name;
        println!("moved {name}");
    } else {
        println!("kept {name}");
    }
    println!("{count}");
}
