fn pick<'a, 'b>(main: &'a String, backup: &'b String, log: &mut Vec<&'a str>) -> &'a str {
    log.push(main);
    if main.is_empty() {
        println!("backup is {}", backup);
        return "none";
    }
    main.as_str()
}

fn main() {
    let main_name = String::from("server");
    let mut log = Vec::new();
    let chosen;
    {
        let backup = String::from("spare");
        chosen = pick(&main_name, &backup, &mut log);
    }
    println!("{} {}", chosen, log.len());
}
