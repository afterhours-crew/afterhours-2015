// Fixture source tree for tools/specs/test_check_specs.py. Not built.
pub mod engine;

pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_two_numbers() {
        assert_eq!(add(2, 3), 5);
    }

    mod nested {
        #[test]
        fn a_brace_in_a_string_does_not_end_the_module() {
            assert_eq!("}", "}");
        }
    }

    #[test]
    fn adds_a_negative_number() {
        assert_eq!(add(2, -3), -1);
    }
}
