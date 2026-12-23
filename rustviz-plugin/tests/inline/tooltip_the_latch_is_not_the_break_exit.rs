// The two continuing arms restore the value before the next iteration.
enum Phase {
    Start(String),
    Middle(String),
    Finish(String),
}

fn drive(mut phase: Phase) -> String {
    loop {
        match phase {
            Phase::Start(mut s) => {
                s.push_str("->mid");
                phase = Phase::Middle(s);
            }
            Phase::Middle(mut s) => {
                s.push_str("->fin");
                phase = Phase::Finish(s);
            }
            Phase::Finish(s) => break s,
        }
    }
}

fn main() {
    let _ = drive(Phase::Start(String::from("go")));
}
