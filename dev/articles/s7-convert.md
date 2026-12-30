# Marshaling and unmarshaling S7 objects with yaml12

Suppose you want to keep some data in a YAML file so it’s easy to read
and edit by hand. When you work with that data in R, you’d like the type
checking, validation, and methods you get with
[S7](https://cran.r-project.org/package=S7).

[`readRDS()`](https://rdrr.io/r/base/readRDS.html) knows which class to
give an object because
[`saveRDS()`](https://rdrr.io/r/base/readRDS.html) saved the class along
with the data. With YAML, we can keep just the data in the file and tell
R which class to construct when we read it back.

[Go’s JSON package](https://pkg.go.dev/encoding/json) calls writing an
object as JSON *marshaling* and reading JSON into an object of a
specified type *unmarshaling*. In Rust, [Serde](https://serde.rs/) calls
these operations *serialization* and *deserialization*.

In our example, yaml12 takes care of reading and writing ordinary R
lists. We’ll write a pair of
[`S7::convert()`](https://rconsortium.github.io/S7/reference/convert.html)
methods to go between a list and an S7 object.

``` r

library(yaml12)
library(S7)
```

## Reading an academic calendar

Here’s a small academic calendar with the start and end dates of each
term.

``` r

yaml <- "
spring:
  start: 2026-01-12
  end: 2026-05-08
fall:
  start: 2026-08-24
  end: 2026-12-11
"

dates <- parse_yaml(yaml)
str(dates$spring)
#> List of 2
#>  $ start: chr "2026-01-12"
#>  $ end  : chr "2026-05-08"
```

yaml12 reads the dates as strings. In R, we’d like each term to have two
`Date` properties. We can also use an S7 validator to check that the
dates are in order.

``` r

Term <- new_class(
  "Term",
  properties = list(start = class_Date, end = class_Date),
  validator = function(self) {
    if (!isTRUE(self@start <= self@end)) {
      "The start date must be on or before the end date."
    }
  }
)
```

`convert(from, to)` chooses a method based on both the class of `from`
and the class you ask for in `to`. We want to convert a list
(`class_list` in S7) to a `Term`.

``` r

method(convert, list(class_list, Term)) <- function(from, to, ...) {
  Term(
    start = as.Date(from[["start"]]),
    end = as.Date(from[["end"]])
  )
}

convert(dates$spring, Term)
#> <Term>
#>  @ start: Date[1:1], format: "2026-01-12"
#>  @ end  : Date[1:1], format: "2026-05-08"
```

Since our method calls `Term()`, it runs the validator we just wrote.
Here’s what happens if someone mistypes the year in the YAML file.

``` r

spring <- dates$spring
spring$end <- "2025-05-08"
convert(spring, Term)
#> Error in `Term()`:
#> ! <Term> object is invalid:
#> - The start date must be on or before the end date.
```

## Editing the calendar in R

We can use [`lapply()`](https://rdrr.io/r/base/lapply.html) to convert
all the terms in the calendar.

``` r

calendar <- lapply(dates, convert, to = Term)
```

Now let’s extend the spring term by a week. In S7, we use `@` to access
a property. If we try to assign the new date as a string, S7 catches the
type mismatch.

``` r

calendar$spring@end <- "2026-05-15"
#> Error in `<Term>@end`:
#> ! <Term>@end must be S3<Date>, not <character>
```

Since `end` is a `Date`, we can just add seven days.

``` r

calendar$spring@end <- calendar$spring@end + 7
calendar$spring
#> <Term>
#>  @ start: Date[1:1], format: "2026-01-12"
#>  @ end  : Date[1:1], format: "2026-05-15"
```

## Writing the calendar back to YAML

For the reverse conversion, we switch the order of the classes in the
method signature and format the dates as strings.

``` r

method(convert, list(Term, class_list)) <- function(from, to, ...) {
  list(
    start = as.character(from@start),
    end = as.character(from@end)
  )
}

updated <- lapply(calendar, convert, to = class_list)
writeLines(format_yaml(updated))
#> spring:
#>   start: 2026-01-12
#>   end: 2026-05-15
#> fall:
#>   start: 2026-08-24
#>   end: 2026-12-11
```

These methods keep just the `start` and `end` fields for each term. If
you add another field to the YAML file, you’ll need to include it in the
class and both methods to keep it when you write the file back.

Finally, let’s check that we get the same S7 objects back when we save
the calendar to a file and read it again.

``` r

path <- tempfile(fileext = ".yaml")
write_yaml(updated, path)
restored <- lapply(read_yaml(path), convert, to = Term)
identical(calendar, restored)
#> [1] TRUE
```
