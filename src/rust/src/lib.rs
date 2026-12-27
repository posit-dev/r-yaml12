mod emitter;
mod handlers;
mod r_ext;
mod r_to_yaml;
mod yaml_to_r;

use crate::r_ext::null;
use crate::r_to_yaml::yaml_body;
use saphyr::{LoadableYamlNode, Yaml};
use savvy::{NumericScalar, Sexp, StringSexp, savvy, savvy_init};
use savvy_ffi::DllInfo;

pub(crate) type Fallible<T> = savvy::Result<T>;

pub(crate) const R_STRING_MAX_BYTES: usize = i32::MAX as usize;
const YAML_PREFIX: &str = "tag:yaml.org,2002:";
const SCALAR_TAGS: &[&str] = &["str", "null", "bool", "int", "float"];

fn api_other(msg: impl Into<String>) -> savvy::Error {
    savvy::Error::new(msg.into())
}

// Saphyr drops core tags on collections without checking the node kind.
// Keep other tags in the same namespace (e.g. !!set) available to handlers.
fn check_core_tag(name: &str, kind: &str) -> Fallible<bool> {
    let expected = match name {
        name if SCALAR_TAGS.contains(&name) => "scalar",
        "seq" => "sequence",
        "map" => "mapping",
        _ => return Ok(false),
    };
    if kind != expected {
        return Err(api_other(format!(
            "YAML tag !!{name} cannot be applied to a {kind}"
        )));
    }
    Ok(true)
}

#[savvy_init]
fn init_yaml12(_dll_info: *mut DllInfo) -> savvy::Result<()> {
    r_ext::init_symbols()
}

fn width_arg(width: Sexp, name: &str) -> savvy::Result<Option<usize>> {
    let invalid = || {
        api_other(format!(
            "`{name}` must be NULL, Inf, or a single number >= 1"
        ))
    };
    if width.is_null() {
        return Ok(None);
    }

    let width = NumericScalar::try_from(width)
        .map_err(|_| invalid())?
        .as_f64();
    if !width.is_finite() {
        return Ok(None);
    }
    if width < 1.0 {
        return Err(invalid());
    }
    Ok(Some(width.floor() as usize))
}

#[savvy]
fn format_yaml_native(value: Sexp, multi: bool, width: Sexp) -> savvy::Result<Sexp> {
    let yaml = r_to_yaml::format_yaml_impl(&value, multi, width_arg(width, "width")?)?;
    let body = yaml_body(&yaml, multi);
    if body.len() > R_STRING_MAX_BYTES {
        return Err(api_other(
            "Formatted YAML exceeds R's 2^31-1 byte string limit",
        ));
    }
    r_ext::string_scalar(body)
}

#[savvy]
fn parse_yaml_native(
    text: StringSexp,
    multi: bool,
    simplify: bool,
    handlers: Sexp,
) -> savvy::Result<Sexp> {
    yaml_to_r::parse_yaml_impl(text, multi, simplify, handlers)
}

#[savvy]
fn dbg_yaml_native(text: StringSexp) -> savvy::Result<Sexp> {
    if text.is_empty() {
        return Ok(null());
    }

    let docs = Yaml::load_from_iter(yaml_to_r::joined_lines_iter(&text)?)
        .map_err(|err| api_other(format!("YAML parse error: {err}")))?;
    savvy::io::r_print(&format!("{:#?}", docs), true);
    Ok(null())
}

fn optional_path_arg(path: Sexp) -> savvy::Result<Option<String>> {
    if path.is_null() {
        return Ok(None);
    }

    let path = StringSexp::try_from(path)
        .map_err(|_| api_other("`path` must be NULL or a single, non-missing string"))?;
    r_ext::path_arg(path).map(Some)
}

#[savvy]
fn read_yaml_native(
    path: StringSexp,
    multi: bool,
    simplify: bool,
    handlers: Sexp,
) -> savvy::Result<Sexp> {
    let path = r_ext::path_arg(path)?;
    yaml_to_r::read_yaml_impl(&path, multi, simplify, handlers)
}

#[savvy]
fn write_yaml_native(
    value: Sexp,
    path: Sexp,
    multi: bool,
    width: Sexp,
    append: bool,
) -> savvy::Result<Sexp> {
    let path = optional_path_arg(path)?;
    r_to_yaml::write_yaml_impl(
        &value,
        path.as_deref(),
        multi,
        width_arg(width, "width")?,
        append,
    )?;
    Ok(value)
}
