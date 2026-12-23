enum Task {
    Open(String),
    Busy(String),
    Done(String),
}

fn drive(mut item: Task) -> String {
    loop {
        match item {
            Task::Open(mut s) => {
                s.push_str("->mid");
                item = Task::Busy(s);
            }
            Task::Busy(mut s) => {
                s.push_str("->fin");
                item = Task::Done(s);
            }
            Task::Done(s) => break s,
        }
    }
}
