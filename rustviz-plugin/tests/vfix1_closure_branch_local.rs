fn main() {
    let show = |flag: bool| {
        if flag {
            let s = String::from("x");
            println!("{s}");
        }
        let t = String::from("y");
        match flag {
            true => {
                let u = t;
                println!("{u}");
            }
            false => println!("no"),
        }
    };
    show(false);
}
