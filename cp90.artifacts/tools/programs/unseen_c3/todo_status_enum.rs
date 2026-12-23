#[derive(Debug, PartialEq)]
enum Status {
    Open,
    Done,
}

#[derive(Debug)]
struct Todo {
    id: u32,
    text: String,
    status: Status,
}

fn finish(todos: &mut Vec<Todo>, id: u32) -> bool {
    for todo in todos.iter_mut() {
        if todo.id == id {
            todo.status = Status::Done;
            return true;
        }
    }
    false
}

fn main() {
    let mut todos = vec![
        Todo { id: 1, text: "Learn Rust".to_string(), status: Status::Open },
        Todo { id: 2, text: "Write a game".to_string(), status: Status::Open },
    ];
    let found = finish(&mut todos, 2);
    println!("Found: {}", found);
    todos.retain(|todo| todo.status != Status::Done);
    for todo in &todos {
        println!("{:?}: {}", todo.id, todo.text);
    }
}
