fn loop_try(s: String, at: usize) -> Option<()> {
    let run = |mut s: String| {
        let saved = s;
        for n in 0..2 {
            if n == at {
                None::<()>?;
            }
            s = String::from("again");
        }
        Some(())
    };
    run(s)
}

fn match_break(mut v: Vec<String>, flag: bool) {
    loop {
        match v.last() {
            Some(item) => {
                println!("{item}");
            }
            None => {
                if flag {
                }
                break;
            }
        }
        v.clear();
    }
}
