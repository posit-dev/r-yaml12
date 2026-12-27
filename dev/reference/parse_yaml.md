# Parse YAML 1.2 document(s) into base R structures.

`parse_yaml()` takes strings of YAML; `read_yaml()` reads from a file
path.

## Usage

``` r
parse_yaml(text, multi = FALSE, simplify = TRUE, handlers = NULL)

read_yaml(path, multi = FALSE, simplify = TRUE, handlers = NULL)
```

## Arguments

- text:

  Character vector; elements are concatenated with `"\n"`.

- multi:

  When `TRUE`, return a list containing all documents in the stream.

- simplify:

  When `FALSE`, keep YAML sequences as R lists instead of simplifying to
  atomic vectors.

- handlers:

  Named list of R functions that transform values with matching custom
  tags. Use the resolved tag name. For example, `list(gizmo = toupper)`
  transforms `!<gizmo> foo` into `"FOO"`.

- path:

  Scalar string path to a YAML file. Tilde prefixes (`~`) are expanded
  as by
  [`base::path.expand()`](https://rdrr.io/r/base/path.expand.html).

## Value

When `multi = FALSE`, returns a parsed R object for the first document.
When `multi = TRUE`, returns a list of parsed documents.

## Details

Custom YAML tags without a corresponding handler are preserved in a
`yaml_tag` attribute. This usually holds the resolved name. When writing
that name would change its meaning, the attribute uses verbatim syntax.
For example, `!<!!null>` keeps its brackets to distinguish the custom
tag from the built-in `!!null`.

A bare `!` requests the default type (string, sequence or mapping) and
leaves no attribute. Built-in tags must match the node kind. For
example, `!!int [1, 2]` is an error because `[1, 2]` is a sequence.
Mappings with keys that are not all simple scalar strings are returned
as a named list with a `yaml_keys` attribute.

## Duplicate mapping keys

`parse_yaml()` and `read_yaml()` throw an error if a key occurs more
than once in the same mapping. Keys are compared after YAML type
resolution and before R handlers run. For example, `key` and `"key"` are
the same string key. Both `1` and `!!int "1"` are integer keys, distinct
from the string key `"1"`.

When a key is itself a mapping, Saphyr compares its entries in order. It
treats `{x: 1, y: 2}` and `{y: 2, x: 1}` as distinct keys.

## Large integers

Quote large identifiers to preserve all their digits. Saphyr compares
integer keys exactly within the signed 64-bit range. After that check,
yaml12 converts integers outside R's non-missing integer range to
doubles. Two distinct keys with absolute values above `2^53` can
therefore appear identical in `yaml_keys`.

Outside the signed 64-bit range, untagged decimal integers can round to
the same double before Saphyr checks for duplicates. Untagged
hexadecimal and octal integers outside this range remain strings. An
explicit `!!int` tag on an out-of-range value causes an error.

## Nesting and alias limits

Saphyr allows up to 256 block mappings and sequences to be open at once.
Flow collections (`[...]` and `{...}`) and sequences aligned with their
parent mapping key do not count toward this limit.

Expanding aliases can add at most 100,000 nodes across the parsed
documents. An alias that would place a node deeper than 512 levels also
causes an error. The root of each document is at level one.

## Examples

``` r
dput(parse_yaml("foo: [1, 2, 3]"))
#> list(foo = 1:3)

# homogeneous sequences simplify by default.
# YAML null maps to NA in otherwise homogeneous sequences.
dput(parse_yaml("foo: [1, 2, 3, null]"))
#> list(foo = c(1L, 2L, 3L, NA))

# mixed type sequence never simplify
dput(parse_yaml("[1, true, cat]"))
#> list(1L, TRUE, "cat")

# use `simplify=FALSE` to always return sequences as lists.
str(parse_yaml("foo: [1, 2, 3, null]", simplify = FALSE))
#> List of 1
#>  $ foo:List of 4
#>   ..$ : int 1
#>   ..$ : int 2
#>   ..$ : int 3
#>   ..$ : NULL

# Parse multiple documents when requested.
stream <- "
---
first: 1
---
second: 2
"
str(parse_yaml(stream, multi = TRUE))
#> List of 2
#>  $ :List of 1
#>   ..$ first: int 1
#>  $ :List of 1
#>   ..$ second: int 2

# Read from a file; keep sequences as lists.
path <- tempfile(fileext = ".yaml")
writeLines("alpha: [true, null]\nbeta: 3.5", path)
str(read_yaml(path, simplify = FALSE))
#> List of 2
#>  $ alpha:List of 2
#>   ..$ : logi TRUE
#>   ..$ : NULL
#>  $ beta : num 3.5
```
