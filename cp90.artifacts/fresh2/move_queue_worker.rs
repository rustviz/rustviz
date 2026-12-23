struct Job {
    id: u32,
    payload: Option<String>,
}

impl Job {
    fn process(self) -> Result<String, u32> {
        match self.payload {
            Some(payload) => Ok(payload),
            None => Err(self.id),
        }
    }
}

fn main() {
    let full = Job { id: 1, payload: Some(String::from("resize image")) };
    let empty = Job { id: 2, payload: None };
    let queue = vec![full, empty];
    let mut finished = Vec::new();

    for job in queue {
        match job.process() {
            Ok(text) => finished.push(text),
            Err(id) => println!("Job {} had nothing to do", id),
        }
    }
    println!("Finished: {:?}", finished);
}
