fn passed(exam: u32, project: u32) -> bool {
    let both = exam >= 50 && project >= 50;
    let average = (exam + project) / 2;
    if exam > 100 || project > 100 {
        false
    } else if both && average >= 60 {
        true
    } else {
        project >= 80 && exam >= 40
    }
}

fn main() {
    let result = passed(48, 90);
    println!("Passed the course? {result}");
}
