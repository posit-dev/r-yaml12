# Changelog

## yaml12 (development version)

- [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now accept handlers for the five built-in scalar types. Use `!!int`,
  `!!float`, `!!bool`, `!!null`, or `!!str` in place of the full tag
  name. For example, `handlers = list("!!int" = identity)` preserves all
  digits of large integers as strings. For types with a handler,
  duplicate keys are checked by tag and decoded text before the handler
  runs.

- [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now error on duplicate mapping keys
  ([\#33](https://github.com/posit-dev/r-yaml12/issues/33)). This
  includes equivalent string keys such as `key` and `"key"`. Previously,
  a repeated key could silently overwrite an earlier value.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now reject duplicate keys supplied through the `yaml_keys` attribute,
  including equivalent tagged keys such as `!!str x` and `x`. They also
  reject invalid scalar keys such as `!!int 1.0`. When a key is itself a
  mapping, both readers and writers compare its entries in order.

- Explicit scalar tags now take precedence over quoting. For example,
  `!!int "1"` parses as the integer `1L`. Reading or writing a built-in
  tag on the wrong kind of node, such as `!!int [1, 2]`, now raises an
  error. A bare `!` now requests the default type without adding a
  `yaml_tag` attribute. For example, `! 12` parses as the string `"12"`.

- Handlers now match custom tags by their resolved names. For example,
  `gizmo` matches `!<gizmo>`, and `tag:yaml.org,2002:set` matches both
  `!!set` and `!<tag:yaml.org,2002:set>`. Without a handler, `yaml_tag`
  now uses verbatim syntax when needed to preserve a custom tag on
  output. For example, `!<!!null>` stays distinct from the built-in
  `!!null`.

- By default,
  [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now convert signed 64-bit integers outside R’s non-missing integer
  range to doubles. Previously, `-2147483648` became `NA`, and large
  integers in sequences could overflow.

- [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now allow up to 256 block mappings and sequences to be open at once.
  Alias expansion has separate limits of 100,000 added nodes across the
  input stream and a nesting depth of 512.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  quote strings containing a byte order mark (U+FEFF) so they round-trip
  through the updated parser.

- Switched to upstream Saphyr 0.5.0 and updated Savvy to 0.11.0. Source
  installs now require Cargo and rustc 1.85 or newer.

- Fixed Windows source builds with Rust 1.100 and newer
  ([@yutannihilation](https://github.com/yutannihilation),
  [\#41](https://github.com/posit-dev/r-yaml12/issues/41)).

- Added a package-owned command for refreshing the complete locked Rust
  dependency snapshot. Its portable archive writer omits macOS metadata
  that can otherwise produce warnings when Windows extracts the vendored
  crates.

- Windows source builds now ignore R startup profiles while selecting
  the Rust target, so profile output cannot become part of Cargo’s
  `--target` argument.

## yaml12 0.2.0 (2026-08-24)

CRAN release: 2026-08-25

- The parser now accepts and ignores reserved directives such as `%***`
  and treats indented `---` text as part of a multiline plain scalar.

- [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now preserve tags in the `tag:yaml.org,2002:` namespace that are not
  converted to built-in R values as a `yaml_tag` attribute.

- [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  now invokes mapping-key handlers once per key.

- [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  no longer adds optional document end (`...`) markers. Written
  documents still begin with `---` and end with a newline.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now emit `Inf`, `-Inf`, and `NaN` as `.Inf`, `-.Inf`, and `.NaN` so
  they round-trip as doubles
  ([\#9](https://github.com/posit-dev/r-yaml12/issues/9)).

- [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  gains an `append` argument for adding YAML documents to existing files
  ([\#4](https://github.com/posit-dev/r-yaml12/issues/4)).

- Replaced the Rust-side R API layer with `savvy`/`savvy-ffi` bindings.
  Source installs now require rustc 1.71 or newer. Vendored Rust crate
  attribution now points to crate repository metadata when Cargo does
  not provide crate authors.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now emit whole-valued doubles with a decimal suffix (for example,
  `100.0` instead of `100`), so parsing the result preserves their R
  double type.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now automatically wrap long single-line strings and multiline strings
  containing unindented, single-line paragraphs separated by exactly one
  blank line. Strings with a safe word boundary are emitted as folded
  block scalars: `>-` preserves no final newline, while `>` preserves
  exactly one. Paragraph breaks and all other string content round-trip
  through
  [`parse_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  unchanged. The new `width` argument controls the target line width;
  `width = NULL` and `width = Inf` disable folded wrapping, mapping keys
  never use block scalars, and unsafe values use a lossless fallback.
  Mapping keys longer than YAML’s implicit-key limit use explicit
  mapping syntax.

- Multiline literal blocks now use explicit indentation indicators to
  preserve leading spaces or tabs. They keep physical blank lines empty
  and preserve later-indented lines. Root literal content is indented so
  document markers inside a string cannot end the scalar.

- [`format_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now quote strings only when YAML 1.2 requires it. Strings such as
  `"yes"`, `"don't"`, `"a,b"`, `"f[0]"`, or `".gitignore"` are emitted
  as plain scalars (YAML 1.2 has no legacy `yes`/`no`/`on`/`off`
  booleans, and indicator characters only need quoting in positions
  where they are ambiguous). Strings the YAML 1.2 core schema would read
  back as null, boolean, or a number (e.g. `"true"`, `"0x1F"`, `"0o17"`,
  `".inf"`) are still quoted, as are structurally unsafe ones (leading
  indicators, `": "`, `" #"`, leading/trailing white space, or
  document-marker prefixes).

- [`read_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/parse_yaml.md)
  and
  [`write_yaml()`](https://posit-dev.github.io/r-yaml12/dev/reference/format_yaml.md)
  now expand tilde prefixes (`~`) in `path`, as by
  [`path.expand()`](https://rdrr.io/r/base/path.expand.html)
  ([\#7](https://github.com/posit-dev/r-yaml12/issues/7)).

- Fixed source installs on Windows ARM64 by selecting the
  `aarch64-pc-windows-gnullvm` Rust target. Windows source installs now
  also fail early with instructions if the required Rust target is not
  installed. The README documents that Windows ARM64 source installs
  also require Microsoft C++ Build Tools with ARM64 components.

- Added a benchmarks article comparing read/write performance against
  the `yaml` package
  ([\#2](https://github.com/posit-dev/r-yaml12/issues/2)).

## yaml12 0.1.0

CRAN release: 2025-12-11

- Initial CRAN submission.
