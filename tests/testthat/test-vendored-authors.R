test_that("vendored Rust authors include savvy crates", {
  authors <- readLines(system.file("AUTHORS", package = "yaml12"), warn = FALSE)

  expected <- sprintf(" - %s 0.11.0: Hiroaki Yutani", c("savvy", "savvy-ffi"))
  expect_true(all(expected %in% authors))
})
