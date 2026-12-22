fn main() {
    let commands = ["add", "send"];
    for command in commands {
        match command {
            "add" => {
                println!("add");
                continue;
            }
            "send" => println!("send"),
            _ => println!("other"),
        }
        println!("done");
    }
}
