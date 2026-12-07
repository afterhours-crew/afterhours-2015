use super::*;

#[test]
fn idles_at_900_rpm() {
    assert_eq!(idle_rpm(), 900);
}

/// Named by no fixture spec: the report lists it as unnamed.
#[test]
fn a_test_no_scenario_names() {}

fn helper_that_is_not_a_test() {}
