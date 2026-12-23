struct Job {
    title: String,
    pages: u32,
}

struct Printer {
    jobs: Vec<Job>,
}

impl Printer {
    fn add(&mut self, job: Job) {
        self.jobs.push(job);
    }

    fn next(&mut self) -> Option<Job> {
        if self.jobs.is_empty() {
            None
        } else {
            Some(self.jobs.remove(0))
        }
    }
}

fn main() {
    let mut printer = Printer { jobs: Vec::new() };
    let title = String::from("Essay");
    let essay = Job { title, pages: 5 };
    printer.add(essay);

    while let Some(job) = printer.next() {
        println!("printing {} with {} pages", job.title, job.pages);
    }
    println!("{} jobs left", printer.jobs.len());
}
