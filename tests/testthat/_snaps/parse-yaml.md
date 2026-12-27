# parse_yaml errors on NA strings regardless of position or length

    Code
      parse_yaml(NA_character_)
    Condition
      Error in `parse_yaml()`:
      ! `text` must not contain NA strings

---

    Code
      parse_yaml(c(NA_character_, "foo: 1"))
    Condition
      Error in `parse_yaml()`:
      ! `text` must not contain NA strings

---

    Code
      parse_yaml(c("foo: 1", NA_character_))
    Condition
      Error in `parse_yaml()`:
      ! `text` must not contain NA strings

---

    Code
      parse_yaml(NA)
    Condition
      Error in `parse_yaml()`:
      ! Argument `text` must be character, not logical

---

    Code
      parse_yaml(NA_integer_)
    Condition
      Error in `parse_yaml()`:
      ! Argument `text` must be character, not integer

---

    Code
      parse_yaml(NA_real_)
    Condition
      Error in `parse_yaml()`:
      ! Argument `text` must be character, not double

---

    Code
      parse_yaml(NA_complex_)
    Condition
      Error in `parse_yaml()`:
      ! Argument `text` must be character, not complex

---

    Code
      parse_yaml(c(NA_character_, NA_character_, "foo: 1"))
    Condition
      Error in `parse_yaml()`:
      ! `text` must not contain NA strings

---

    Code
      parse_yaml(c("foo: 1", "bar: 2", NA_character_))
    Condition
      Error in `parse_yaml()`:
      ! `text` must not contain NA strings

# parse_yaml errors clearly on invalid canonical tags

    Code
      parse_yaml("!!int foo")
    Condition
      Error in `parse_yaml()`:
      ! Unsupported YAML: Encountered an invalid YAML scalar value

---

    Code
      parse_yaml("!!null foo")
    Condition
      Error in `parse_yaml()`:
      ! Unsupported YAML: Encountered an invalid YAML scalar value

