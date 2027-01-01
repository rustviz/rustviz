fn send(parcel: String) {}

fn today(ready: bool, parcel: String) {
    if ready {
        send(parcel);
        // Has the parcel gone?
    }
    println!("Next order");
}

fn destination(zone: u8, item: String) {
    match zone {
        0 => send(item),
        1 => {
            println!("{item}");
            send(item);
        }
        _ => {}
    }
}

fn held(ready: bool, text: String) {
    let r = &text;
    if ready {
        println!("{r}");
    } else {
        send(
            text
        );
    }
}
