fn f(b: Box<Box<[String;4]>>) -> String {
    let [_, x, _, _] = **b;
    x
}
