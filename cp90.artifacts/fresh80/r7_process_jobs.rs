fn main() {
    let jobs = vec![
        String::from("resize"),
        String::from("skip"),
        String::from("upload"),
        String::from("stop"),
        String::from("email"),
    ];
    let mut finished = Vec::new();

    for job in jobs {
        if job == "skip" {
            continue;
        }
        if job == "stop" {
            println!("Stopping early");
            break;
        }
        finished.push(job);
    }

    println!("Finished: {:?}", finished);
}
