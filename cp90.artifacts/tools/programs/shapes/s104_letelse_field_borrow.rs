struct Queue {
    names: Vec<String>,
    served: u32,
}

fn serve(queue: &mut Queue) {
    let Some(name) = queue.names.first() else {
        println!("nobody is waiting");
        return;
    };
    println!("serving {name}");
    queue.served += 1;
    queue.names.remove(0);
}
