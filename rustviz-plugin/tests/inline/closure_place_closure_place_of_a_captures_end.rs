fn main() {
    let note = String::from("milk");
    let later = true;
    if later {
        let job = || {
            let sent = note;
            println!("{sent}");
        };
        job();
    } else {
        println!("{note}");
    }
}
