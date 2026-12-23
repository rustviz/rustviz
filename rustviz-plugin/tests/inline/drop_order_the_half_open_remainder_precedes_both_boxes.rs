fn f(b: Box<Box<[String;3]>>) -> String {
    let [x, _, _] = **b;
    x
}
