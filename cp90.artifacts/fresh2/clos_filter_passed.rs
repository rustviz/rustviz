struct Student {
    name: String,
    score: u32,
}

impl Student {
    fn has_passed(&self, limit: u32) -> bool {
        self.score >= limit
    }
}

fn main() {
    let students = vec![
        Student { name: String::from("Amir"), score: 82 },
        Student { name: String::from("Beth"), score: 45 },
        Student { name: String::from("Chen"), score: 67 },
    ];
    let passing = 60;

    let passed: Vec<&Student> = students
        .iter()
        .filter(|student| student.has_passed(passing))
        .collect();

    for student in &passed {
        println!("{} passed with {}", student.name, student.score);
    }
    println!("{} of {} passed", passed.len(), students.len());
}
