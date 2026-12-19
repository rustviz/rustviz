"""Break the pair and its antecedent on individual, reachable SVG elements."""
from svg_edits import change,run
name='aggregate_iterator_controls_agg7'
mark='r@L22:dot:acquire'
for x,y in [('immutable','mutable'),('copied','moved'),('next item','first item'),(', r ', ', q '),
            ('When this iterator yields an item after another ends','When one iterator yields an item and another ends')]:
    change(name,mark,'loop receipt',x,y)
change('deferred_init_loop','i@L10:dot:acquire','loop receipt','next i32','next u32')
change('for_element_move_forms','w@b4_p1@L9:dot:acquire','loop receipt','String moved','String copied')
change('borrow_ends_from_facts_review','x@L22:dot:acquire','loop receipt','mutable reference moved','mutable reference copied')
change('shapes/cr_n19_oneline_loop','x@b4_p1@L7:dot:acquire+static_lend+ref_go_out_of_scope','loop receipt','copied','moved')
change('shadow_matrix_patterns','y₂@L35:dot:acquire','loop receipt','y₂ ','y ')
change('shapes/v13_s34_box_dyn_vec','a@L25:dot:acquire','loop receipt','copied','moved')
run()
