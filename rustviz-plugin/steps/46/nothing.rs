struct Mark;

enum Phase {
    Open,
    Closed,
}

fn signal(c: bool) -> Phase {
    let start = Phase::Open;
    if c {
        let line = Mark;
        let nothing: Option<String> = None;
        let done = Phase::Closed;
        done
    } else {
        start
    }
}

fn missing(c: bool, s: Option<String>) {
    if c {
        let empty: Option<String> = None;
        println!("{empty:?}");
    } else {
        println!("{s:?}");
    }
}
