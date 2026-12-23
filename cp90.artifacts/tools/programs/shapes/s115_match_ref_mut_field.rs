struct Lamp {
    label: Option<String>,
    on: bool,
}

fn switch(lamp: &mut Lamp) {
    match &mut lamp.label {
        Some(label) => {
            label.push('!');
            println!("{label}");
        }
        None => println!("no label"),
    }
    lamp.on = !lamp.on;
}
