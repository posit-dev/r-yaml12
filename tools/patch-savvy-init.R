# Keep errors attributed to the R wrapper and require registered symbols.
path <- "src/init.c"
contents <- paste(readLines(path), collapse = "\n")

patch_once <- function(text, old, new) {
  if (grepl(new, text, fixed = TRUE)) {
    return(text)
  }
  matches <- gregexpr(old, text, fixed = TRUE)[[1L]]
  if (length(matches) != 1L || matches == -1L) {
    stop("Unexpected Savvy output in ", path, call. = FALSE)
  }
  sub(old, new, text, fixed = TRUE)
}

contents <- patch_once(
  contents,
  'Rf_errorcall() directly.\n            Rf_errorcall(R_NilValue, "%s", CHAR(res_aligned));',
  'Rf_error() directly.\n            Rf_error("%s", CHAR(res_aligned));'
)
contents <- patch_once(
  contents,
  "R_useDynamicSymbols(dll, FALSE);",
  "R_useDynamicSymbols(dll, FALSE);\n    R_forceSymbols(dll, TRUE);"
)
writeLines(contents, path)
