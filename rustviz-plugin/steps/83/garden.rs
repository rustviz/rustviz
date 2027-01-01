struct Plant {
    name: String,
    dry: bool,
    days: u32,
}

fn main() {
    let mint = Plant {
        name: String::from("Mint"),
        dry: true,
        days: 2,
    };
    let sunny = false;

    if mint.dry && mint.days >= 2 {
        println!("Water the {}.", mint.name);
    } else if sunny || mint.dry {
        println!("Check again tonight.");
    } else {
        println!("Check tomorrow.");
    }
}
