struct Student {
    name: String,
    score: u32,
}

fn grade(student: &mut Student) {
    let name = &student.name;
    if student.score >= 90 {
        println!("{name}: excellent");
    } else if student.score >= 50 {
        println!("{name}: passed");
    } else {
        println!("{name}: try again");
    }
    student.score = 0;
}
