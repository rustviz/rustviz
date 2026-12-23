enum Phase {
    Start(String),
    Middle(String),
    Finish(String),
}
fn drive(mut phase: Phase) -> String {
    loop {
        match phase {
            Phase::Start(s) => {
                phase = Phase::Middle(s);
            }
            Phase::Middle(s) => {
                phase = Phase::Finish(s);
            }
            Phase::Finish(s) => break s,
        }
    }
}
