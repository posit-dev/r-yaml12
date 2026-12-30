
<!-- README.md is generated from README.Rmd. Please edit that file -->

# yaml12 <a href="https://posit-dev.github.io/r-yaml12/"><img src="man/figures/logo.png" align="right" height="136" alt="yaml12 website" /></a>

<!-- badges: start -->

[![R-CMD-check](https://github.com/posit-dev/r-yaml12/actions/workflows/R-CMD-check.yaml/badge.svg)](https://github.com/posit-dev/r-yaml12/actions/workflows/R-CMD-check.yaml)

<!-- badges: end -->

A YAML 1.2 parser/formatter for R, implemented in Rust for speed and
correctness. Built on the excellent
[`saphyr`](https://github.com/saphyr-rs/saphyr) crate.

Compared with YAML 1.1’s type library, YAML 1.2’s recommended core
schema uses more conservative type inference for unquoted values. The
[YAML 1.1 versus 1.2 quick
reference](https://posit-dev.github.io/r-yaml12/articles/yaml-2-minute-intro.html#why-yaml-12)
summarizes the differences.

## Installation

You can install yaml12 from CRAN with:

``` r
install.packages("yaml12")
```

You can install the development version of yaml12 from
[GitHub](https://github.com/) with:

``` r
# install.packages("pak")
pak::pak("posit-dev/r-yaml12")
```

### Windows ARM64 source installs

On Windows ARM64, source installs require the Rust target used by
Rtools45:

``` sh
rustup target add aarch64-pc-windows-gnullvm
```

They also require Microsoft C++ Build Tools with ARM64 components. Cargo
uses the Microsoft linker for host-side Rust procedural macros during
the source build. Binary installs do not run Cargo and do not need this
setup.

## Quick start

``` r
library(yaml12)

yaml <- "
title: A modern YAML parser and emitter written in Rust
properties: [fast, correct, safe, simple]
sequences:
  simplify: true
"

doc <- parse_yaml(yaml)
str(doc)
#> List of 3
#>  $ title     : chr "A modern YAML parser and emitter written in Rust"
#>  $ properties: chr [1:4] "fast" "correct" "safe" "simple"
#>  $ sequences :List of 1
#>   ..$ simplify: logi TRUE
```

### Reading and writing files

``` r
value_out <- list(alpha = 1L, nested = c(TRUE, NA))

write_yaml(value_out, "my.yaml")
value_in <- read_yaml("my.yaml")

stopifnot(identical(value_out, value_in))

# Multi-document streams
docs_out <- list(list(foo = 1L), list(bar = c(2L, NA)))

write_yaml(docs_out, "my-multi.yaml", multi = TRUE)
docs_in <- read_yaml("my-multi.yaml", multi = TRUE)

stopifnot(identical(docs_in, docs_out))
```

### Tag handlers

Use `handlers` to tell `parse_yaml()` and `read_yaml()` how to convert
tagged values. The `!upper` handler below converts strings to uppercase,
and the `!expr` handler evaluates an R expression.

``` r
yaml <- "
- !upper [rust, r]
- !expr 6 * 7
"

handlers <- list(
  "!expr"  = function(x) eval(str2lang(x), baseenv()),
  "!upper" = toupper
)

str(parse_yaml(yaml, handlers = handlers))
#> List of 2
#>  $ : chr [1:2] "RUST" "R"
#>  $ : num 42
```

Handlers also work when yaml12 infers the tag. The unquoted ID below
would lose precision as an R double. The `!!int` handler receives the
original text, so `identity` preserves every digit.

``` r
handlers <- list("!!int" = identity)
str(parse_yaml("id: 9007199254740993", handlers = handlers))
#> List of 1
#>  $ id: chr "9007199254740993"
```

### Non-string mapping keys

YAML mappings can use keys that R cannot store directly as names (for
example, booleans, numbers, or tagged strings). When that happens,
`parse_yaml()` still returns a named list but also attaches a
`yaml_keys` attribute containing the original YAML keys:

``` r
yaml <- "
true: a
null: b
!custom foo: c
"

parsed <- parse_yaml(yaml)

stopifnot(identical(
  parsed,
  structure(
    list("a", "b", "c"),
    names = c("", "", ""),
    yaml_keys = list(TRUE, NULL, structure("foo", yaml_tag = "!custom"))
  )
))
```

### Formatting and round-tripping

The `yaml_tag` and `yaml_keys` attributes are also hooks for customizing
output: tags on values round-trip, and `yaml_keys` allows you to emit
mappings with non-string or tagged keys that can’t be represented as an
R name.

``` r
obj <- list(
  seq = 1:2,
  map = list(key = "value"),
  tagged = structure("1 + 1", yaml_tag = "!expr"),
  keys = structure(
    list("a", "b", "c"),
    names = c("plain", "", ""),
    yaml_keys = list("plain", TRUE, structure("foo", yaml_tag = "!custom"))
  )
)

yaml <- format_yaml(obj)
cat(yaml)
#> seq:
#>   - 1
#>   - 2
#> map:
#>   key: value
#> tagged: !expr 1 + 1
#> keys:
#>   plain: a
#>   true: b
#>   !custom foo: c

roundtripped <- parse_yaml(yaml)
identical(obj, roundtripped)
#> [1] TRUE
```

## Documentation

- YAML quick primer and YAML 1.1 versus 1.2 quick reference:
  <https://posit-dev.github.io/r-yaml12/articles/yaml-2-minute-intro.html>.
- Tags, handlers, anchors, and advanced YAML features:
  <https://posit-dev.github.io/r-yaml12/articles/yaml-tags-and-advanced-features.html>.
