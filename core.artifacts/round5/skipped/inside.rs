fn inside() {
    let (a,b) = {
        let tucked = String::new(); // rustviz: skip
        let other = tucked;
        (other, 3)
    };
    let job = move || {
        let owner = a; // rustviz: skip
        let target = owner;
        (b,target)
    };
    drop(job());
}
fn no_binding() {
    let s = String::new();
    let _ = s; // rustviz: skip
    drop(s);
}
fn branches(flag: bool) {
    let choice = if flag {
        let s = String::new();
        s
    } else {
        String::new()
    }; // rustviz: skip
    drop(choice);
}
async fn later() {
    let input = String::from("s"); // rustviz: skip
    let future = async { input.len() };
    let n = future.await;
    let _ = n;
}
fn hidden_job() {
    let v = 1;
    let worker = || v + 1; // rustviz: skip
    let result = worker();
    let _ = result;
}
