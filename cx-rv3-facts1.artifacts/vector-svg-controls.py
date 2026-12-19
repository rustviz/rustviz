"""Render each corrupted mark through the viewer in one style at a time."""
from svg_edits import change,run,jobs
for stem,mark,x,y in [
    ('approx_element_ref_689','x@L8:dot:mutable_lend','element 0','element 1'),
    ('approx_element_ref_689','x@L8:dot:mutable_lend','mut on x','mut on slots'),
    ('approx_element_ref_689','x@L8:dot:mutable_lend','mutable','immutable'),
    ('approx_element_ref_689','x@L8:dot:mutable_lend',' x ',' slots '),
    ('for_ref_holder_1389','b@L9:dot:mutable_lend','element 1','element 0'),
    ('for_ref_holder_1389','d@L16:dot:static_lend','element 1','element 0'),
    ('holder_borrows_1094','a@L28:dot:static_lend','element 0','element 1'),
    ('holder_borrows_1094','a@L28:call:pass_by_static_reference','element 0','element 1'),
    ('return_nested_place','ps@b33_p2@L79:dot:static_lend+static_reacquire','index’s result','ps'),
    ('return_nested_place','ps@b33_p2@L79:call:pass_by_static_reference','index’s result','ps'),
    ('read_through_element_ref','a@L16:dot:static_lend','field r','field y'),
    ('write_through_element_ref','z@L27:dot:mutable_lend','field r','field z'),
    ('write_through_element_ref','z@L27:dot:mutable_lend','element 0','element 1'),
    ('nrfix2_operator_calls','one@L34:dot:static_lend+static_reacquire','element 0','element 1'),
    ('nrfix2_operator_calls','one@L34:call:pass_by_static_reference','element 0','element 1'),
]:
    if ":call:" in mark:
        # The viewer combines call and dot. The clause lives on the dot.
        # Check that the corrupt words are caught on the call as well.
        for label,f,target,issue,style in jobs[-2:]:
            assert f==stem and ":dot:" in target
            jobs.append((label,f,mark,issue,style))
    else:
        change(stem,mark,"vector reborrow",x,y)
run()
