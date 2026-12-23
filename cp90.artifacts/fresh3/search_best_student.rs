struct Student {
    name: String,
    grade: f64,
}

fn best_student(students: &Vec<Student>) -> Option<&Student> {
    let mut best = students.first()?;
    for student in students {
        if student.grade > best.grade {
            best = student;
        }
    }
    Some(best)
}

fn main() {
    let students = vec![
        Student { name: String::from("Lena"), grade: 1.7 },
        Student { name: String::from("Omar"), grade: 3.9 },
        Student { name: String::from("Julia"), grade: 3.2 },
    ];
    match best_student(&students) {
        Some(student) => println!("Best: {} ({})", student.name, student.grade),
        None => println!("No students"),
    }
    println!("{} students in total", students.len());
}
