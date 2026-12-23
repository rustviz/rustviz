use std::collections::HashMap;

struct GradeBook {
    grades: HashMap<String, Vec<u32>>,
}

impl GradeBook {
    fn record(&mut self, student: &str, grade: u32) {
        let list = self.grades.entry(student.to_string()).or_insert(Vec::new());
        list.push(grade);
    }

    fn average(&self, student: &str) -> Option<f64> {
        let list = self.grades.get(student)?;
        if list.is_empty() {
            return None;
        }
        let sum: u32 = list.iter().sum();
        Some(sum as f64 / list.len() as f64)
    }
}

fn main() {
    let mut book = GradeBook { grades: HashMap::new() };
    book.record("Mia", 90);
    book.record("Mia", 84);
    book.record("Leo", 77);

    match book.average("Mia") {
        Some(average) => println!("Mia has an average of {}", average),
        None => println!("Mia has no grades"),
    }
}
