# R CMD build can wrap the field between the operator and the version.
requirements <- read.dcf("DESCRIPTION", fields = "SystemRequirements")[[1L]]
requirements <- strsplit(gsub("[[:space:]]+", " ", requirements), ", ")[[1L]]

# Match the search order used by Makevars.
Sys.setenv(
  PATH = paste(
    Sys.getenv("PATH"),
    file.path(Sys.getenv("HOME"), ".cargo", "bin"),
    sep = .Platform$path.sep
  )
)

# Cargo and rustc can be packaged separately and have different versions.
check_rust_tool <- function(name) {
  requirement <- requirements[startsWith(requirements, paste0(name, " "))]
  stopifnot(length(requirement) == 1L)
  minimum <- sub("^.*>= ", "", requirement)
  command <- tolower(name)
  install <- paste(
    sprintf("Please install %s >= %s from https://rustup.rs/", name, minimum),
    "or use your OS package manager.",
    paste(" - Debian/Ubuntu: apt-get install", command),
    paste(" - Fedora/CentOS: dnf install", command),
    " - macOS: brew install rust",
    sep = "\n"
  )

  if (!nzchar(Sys.which(command))) {
    stop(command, " was not found on PATH.\n", install, call. = FALSE)
  }

  version <- system2(command, "--version", stdout = TRUE)
  if (!is.null(attr(version, "status"))) {
    stop("Failed to run ", command, " --version.", call. = FALSE)
  }
  message("Using ", version)
  current <- regmatches(version, regexpr("[0-9]+[.][0-9]+[.][0-9]+", version))
  stopifnot(length(current) == 1L)
  if (utils::compareVersion(current, minimum) < 0L) {
    stop("Found ", name, " ", current, ".\n", install, call. = FALSE)
  }
}

check_rust_tool("Cargo")
check_rust_tool("rustc")
