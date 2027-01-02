# Where is the string slice made?

[trimmed and annotated](86/trim_or_keep.rs) choose between
`a.trim()` and `&a`. Both give `r` a string slice. With the
type written, rustc puts the conversion on `&a`. With the type
inferred, it can put that conversion on the enclosing block.

* **The last value supplies the slice.** The [source reader](../src/steps/written.rs)
  checks the built-in dereference of `&String`, the shared
  dereference of the standard `String` and the shared borrow of
  `str`. Follow only block tails and selected arms to the
  supplying expression. For a leaf the type before conversion
  stays `&String`. This preserves the type of the saved reference
  and the signature of `page` in [saved_text](86/saved_text.rs).
* **The completion stays at the adjusted expression.** In
  [print](86/the_last_line.rs) the borrow is on line 13.
  Delivery follows the close on line 14. The source accounts
  for the block and its locals first. The [instruction reader](../src/steps/replay/control.rs)
  follows the final reborrow, the actual `Deref` call and its
  own input back through private locals. Each [conversion](../src/steps/replay/loans.rs)
  must preserve the supplier and the required loans.
* **One conversion can serve several arms.** In
  [two_flags](86/label_or_none.rs), the inner test supplies
  either `&a` or `&b`. Both paths use the same conversion
  after the join. The other outer arm supplies a literal.
  [Changing](../src/steps/audit/tests/paths.rs) the closing
  order, omitting one conversion or giving the conversion to
  an input of `page` fails even if both histories agree.

No arbitrary dereference or conversion is admitted on the
strength of another arm's type.
