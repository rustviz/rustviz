struct Tray {
    cup: String,
    spoons: u32,
}

fn main() {
    let mut tray = Tray { cup: String::from("tea"), spoons: 0 };
    let mut served = Vec::new();
    for guest in ["Ann", "Ben"] {
        served.push(tray.cup);
        tray.cup = format!("coffee for {guest}");
        tray.spoons += 1;
    }
    let Tray { cup, spoons } = tray;
    println!("{served:?} {cup} {spoons}");
}
