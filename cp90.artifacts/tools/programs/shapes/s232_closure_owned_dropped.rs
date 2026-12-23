fn finish(log: String, save: bool) {
    let size = log.len();
    let close = move || {
        if save {
            println!("saving {log}");
        }
        drop(log);
    };
    println!("closing");
    close();
    println!("{size} bytes");
}
