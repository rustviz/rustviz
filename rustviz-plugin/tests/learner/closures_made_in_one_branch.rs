fn main() {
    let ticket = String::from("A7");
    let express = false;
    if express {
        let stamp = move || println!("express {ticket}");
        stamp();
        stamp();
    } else {
        println!("normal {ticket}");
    }
    println!("next, please");
}
