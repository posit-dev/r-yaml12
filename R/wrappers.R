#' @usage NULL
#' @useDynLib yaml12, .registration = TRUE
NULL

#' Parse YAML 1.2 document(s) into base R structures.
#'
#' `parse_yaml()` takes strings of YAML; `read_yaml()` reads from a file path.
#'
#' Custom YAML tags without a corresponding handler are preserved in a
#' `yaml_tag` attribute. This usually holds the resolved name. When writing
#' that name would change its meaning, the attribute uses verbatim syntax.
#' For example, `!<!!null>` keeps its brackets to distinguish the custom
#' tag from the built-in `!!null`.
#'
#' A bare `!` requests the default type (string, sequence or mapping)
#' and leaves no attribute. Built-in tags must match the node kind.
#' For example, `!!int [1, 2]` is an error because `[1, 2]`
#' is a sequence. Mappings with keys that are not all simple scalar strings
#' are returned as a named list with a `yaml_keys` attribute.
#'
#' @section Scalar handlers:
#' The handler names `!!int`, `!!float`, `!!bool`, `!!null`, and `!!str` are
#' reserved for built-in scalar types. You can also use the full tag name,
#' e.g. `tag:yaml.org,2002:int` for `!!int`. Registering both spellings for
#' the same type is an error. A bare name like `int` matches the custom tag
#' `!<int>`.
#'
#' Handlers apply to both keys and values, whether the tag is implicit
#' or explicit. A `!!str` handler also sees ordinary mapping names.
#'
#' The handler receives a single string after YAML quoting and escapes
#' have been decoded. For example, `+0016` and `!!int "+0016"` both pass
#' `"+0016"` to the integer handler. An untagged `"16"` goes to the
#' string handler if one is registered. For an explicit tag, the handler
#' decides whether the text is valid, so even `!!int abc` passes `"abc"`
#' to the integer handler.
#' Sequences containing handled scalars are returned as lists.
#'
#' @section Duplicate mapping keys:
#' `parse_yaml()` and `read_yaml()` throw an error if a key occurs more than
#' once in the same mapping. Keys are compared before R handlers run.
#' By default, keys are compared by value. For example, `key` and `"key"`
#' are the same string key. Both `1` and `!!int "1"` are integer keys,
#' distinct from the string key `"1"`.
#'
#' For types with a handler, keys are compared by tag and decoded text.
#' With an integer handler, `16` and `0x10` are distinct, while `16` and
#' `!!int "16"` still count as duplicates. If a handler turns distinct keys
#' into the same R key, both entries are kept. Resolve any duplicates
#' before calling [format_yaml()] or [write_yaml()].
#'
#' When a key is itself a mapping, Saphyr compares its entries in order.
#' It treats `{x: 1, y: 2}` and `{y: 2, x: 1}` as distinct keys.
#'
#' @section Large integers:
#' To preserve all digits, quote large identifiers or use an integer
#' handler. An integer handler receives decimal, hexadecimal (`0x`) and
#' octal (`0o`) integers even outside the signed 64-bit range.
#'
#' By default, Saphyr compares integer keys exactly within the signed
#' 64-bit range. After that check,
#' yaml12 converts integers outside R's non-missing integer range to doubles.
#' Two distinct keys with absolute values above `2^53` can therefore appear
#' identical in `yaml_keys`.
#'
#' Outside the signed 64-bit range, untagged decimal integers can round to
#' the same double before Saphyr checks for duplicates. Untagged hexadecimal
#' and octal integers outside this range remain strings. An explicit `!!int`
#' tag on an out-of-range value causes an error.
#'
#' @section Nesting and alias limits:
#' Saphyr allows up to 256 block mappings and sequences to be open at once.
#' Flow collections (`[...]` and `{...}`) and sequences aligned with their
#' parent mapping key do not count toward this limit.
#'
#' Expanding aliases can add at most 100,000 nodes across the parsed
#' documents. An alias that would place a node deeper than 512 levels also
#' causes an error. The root of each document is at level one.
#'
#' @param text Character vector; elements are concatenated with `"\n"`.
#' @param path Scalar string path to a YAML file. Tilde prefixes (`~`) are
#'   expanded as by [base::path.expand()].
#' @param multi When `TRUE`, return a list containing all documents in the
#'   stream.
#' @param simplify When `FALSE`, keep YAML sequences as R lists instead of
#'   simplifying to atomic vectors.
#' @param handlers Named list of R functions for built-in scalar types or
#'   custom tags. Use a built-in scalar shorthand such as `!!int` or the
#'   resolved tag name. For example, `list(gizmo = toupper)` transforms
#'   `!<gizmo> foo` into `"FOO"`.
#' @return When `multi = FALSE`, returns a parsed R object for the first
#'   document. When `multi = TRUE`, returns a list of parsed documents.
#' @rdname parse_yaml
#' @examples
#' dput(parse_yaml("foo: [1, 2, 3]"))
#'
#' # Keep every digit of an unquoted identifier.
#' handlers <- list("!!int" = identity)
#' str(parse_yaml("id: 9007199254740993", handlers = handlers))
#'
#' # homogeneous sequences simplify by default.
#' # YAML null maps to NA in otherwise homogeneous sequences.
#' dput(parse_yaml("foo: [1, 2, 3, null]"))
#'
#' # mixed type sequence never simplify
#' dput(parse_yaml("[1, true, cat]"))
#'
#' # use `simplify=FALSE` to always return sequences as lists.
#' str(parse_yaml("foo: [1, 2, 3, null]", simplify = FALSE))
#'
#' # Parse multiple documents when requested.
#' stream <- "
#' ---
#' first: 1
#' ---
#' second: 2
#' "
#' str(parse_yaml(stream, multi = TRUE))
#'
#' # Read from a file; keep sequences as lists.
#' path <- tempfile(fileext = ".yaml")
#' writeLines("alpha: [true, null]\nbeta: 3.5", path)
#' str(read_yaml(path, simplify = FALSE))
#' @export
parse_yaml <- function(text, multi = FALSE, simplify = TRUE, handlers = NULL) {
  .Call(savvy_parse_yaml_native__impl, text, multi, simplify, handlers)
}

#' Debug helper: print saphyr `Yaml` nodes without converting to R objects.
#'
#' @noRd
dbg_yaml <- function(text) {
  invisible(.Call(savvy_dbg_yaml_native__impl, text))
}

#' Format or write R objects as YAML 1.2.
#'
#' @description
#' `format_yaml()` returns YAML as a character string. `write_yaml()` writes a
#' YAML stream to a file or stdout and starts every document with a document
#' start (`---`) marker. Both functions honor a `yaml_tag` attribute on values
#' (see examples). Built-in tags must match the node kind. For example,
#' `!!seq` requires a sequence.
#'
#' Mapping keys must be unique. Both functions check the keys supplied in
#' the `yaml_keys` attribute, or the list names when that attribute is absent.
#' Keys in `yaml_keys` must be distinct both before and after resolving
#' tags. Numeric `-0` and `0` are equal even when both have `yaml_tag = "!!str"`.
#' Use the strings `"-0.0"` and `"0.0"` to keep the two spellings distinct.
#' As in [parse_yaml()], the order of entries matters when a key is itself
#' a mapping.
#'
#' Tagged scalar keys must resolve to valid YAML values. For example, use the
#' integer `1L` with `yaml_tag = "!!int"` since the double `1` would be
#' written as `1.0`.
#'
#' Long single-line strings and multiline strings containing unindented,
#' single-line paragraphs separated by exactly one blank line are
#' automatically wrapped when a line would be wider than `width` columns and
#' has a safe word boundary. Wrapped strings use a YAML folded block scalar:
#' `>-` preserves no final newline, while `>` preserves exactly one. Paragraph
#' breaks and all other string content round-trip through `parse_yaml()`
#' unchanged. Strings that cannot be folded losslessly use a literal or quoted
#' representation, and mapping keys are never wrapped.
#'
#' Literal blocks use explicit indentation indicators when needed to preserve
#' leading spaces or tabs. They keep physical blank lines empty and preserve
#' later-indented lines.
#'
#' @param value Any R object composed of lists, atomic vectors, and scalars.
#' @param path Scalar string file path to write YAML to when using
#'   `write_yaml()`. Tilde prefixes (`~`) are expanded as by
#'   [base::path.expand()]. When `NULL` (the default), write to R's standard
#'   output connection.
#' @param multi When `TRUE`, treat `value` as a list of YAML documents and
#'   encode a stream.
#' @param append When `TRUE`, append to `path` instead of replacing it. Defaults
#'   to `FALSE`.
#' @param width Target maximum line width in columns. Long single-line strings
#'   and unindented paragraphs with safe word boundaries are wrapped.
#'   Individual lines may still exceed `width` when there is no safe break
#'   point (e.g. a single long word) or under deep indentation. Use `NULL` or
#'   `Inf` to disable wrapping.
#' @return `format_yaml()` returns a scalar character string containing YAML.
#'   `write_yaml()` invisibly returns `value`.
#' @rdname format_yaml
#' @export
#' @examples
#' cat(format_yaml(list(foo = 1, bar = list(TRUE, NA))))
#'
#' docs <- list("first", "second")
#' cat(format_yaml(docs, multi = TRUE))
#'
#' tagged <- structure("1 + 1", yaml_tag = "!expr")
#' cat(tagged_yaml <- format_yaml(tagged), "\n")
#'
#' dput(parse_yaml(tagged_yaml))
format_yaml <- function(value, multi = FALSE, width = 80L) {
  .Call(savvy_format_yaml_native__impl, value, multi, width)
}

#' Read YAML 1.2 document(s) from a file path.
#'
#' @rdname parse_yaml
#' @export
read_yaml <- function(path, multi = FALSE, simplify = TRUE, handlers = NULL) {
  .Call(savvy_read_yaml_native__impl, path, multi, simplify, handlers)
}

#' Write an R object as YAML 1.2 to a file.
#'
#' @rdname format_yaml
#' @examples
#'
#'
#' write_yaml(list(foo = 1, bar = list(2, "baz")))
#'
#' write_yaml(list("foo", "bar"), multi = TRUE)
#'
#' tagged <- structure("1 + 1", yaml_tag = "!expr")
#' write_yaml(tagged)
#' @export
write_yaml <- function(
  value,
  path = NULL,
  multi = FALSE,
  append = FALSE,
  width = 80L
) {
  invisible(
    .Call(savvy_write_yaml_native__impl, value, path, multi, width, append)
  )
}
