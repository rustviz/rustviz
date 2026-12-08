fn main() {
    {
        static VALUE: i32 = 1;
        let reference = &VALUE;
        assert_eq!(*reference, 1);
    }
    {
        static VALUE: i32 = 2;
        let reference = &VALUE;
        assert_eq!(*reference, 2);
    }
}
