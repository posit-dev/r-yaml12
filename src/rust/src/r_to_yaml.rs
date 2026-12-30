use crate::emitter::YamlEmitter;
use crate::r_ext;
use crate::yaml_to_r::load_yaml_documents;
use crate::{Fallible, YAML_PREFIX, api_other};
use saphyr::{Mapping, Scalar, Tag, Yaml};
use saphyr_parser::{Event, Parser};
use savvy::{
    IntegerSexp, ListSexp, LogicalSexp, NotAvailableValue, RealSexp, Sexp, StringSexp, TypedSexp,
};
use savvy_ffi as ffi;
use std::{borrow::Cow, collections::HashSet, fs, io::Write, os::raw::c_char};

pub(crate) fn yaml_body(yaml: &str, multi: bool) -> &str {
    if multi || !yaml.starts_with("---\n") {
        yaml
    } else {
        &yaml[4..]
    }
}

fn emit_yaml_documents(
    docs: &[Yaml<'static>],
    multi: bool,
    width: Option<usize>,
) -> Fallible<String> {
    if docs.is_empty() {
        return if multi {
            Ok(String::from("---\n"))
        } else {
            Ok(String::new())
        };
    }
    let mut output = String::new();
    let mut emitter = YamlEmitter::new(&mut output);
    emitter.string_wrap_width(width);
    if multi {
        emitter
            .dump_docs(docs)
            .map_err(|err| api_other(err.to_string()))?;
    } else {
        emitter
            .dump(&docs[0])
            .map_err(|err| api_other(err.to_string()))?;
    }
    Ok(output)
}

fn write_to_r_stdout(mut content: String) -> Fallible<()> {
    // R character vectors cannot contain embedded NUL bytes, so it is safe to
    // emit the YAML buffer without scanning for interior terminators.
    debug_assert!(
        !content.as_bytes().contains(&0),
        "R character data cannot contain embedded NULs",
    );
    content.push('\0');
    unsafe {
        savvy::unwind_protect(|| {
            ffi::Rprintf(c"%s".as_ptr(), content.as_ptr() as *const c_char);
            ffi::R_NilValue
        })?;
    }
    Ok(())
}

fn robj_to_yaml(robj: &Sexp) -> Fallible<Yaml<'static>> {
    let node = match Sexp(robj.0).into_typed() {
        TypedSexp::Null(_) => Ok(Yaml::Value(Scalar::Null)),
        TypedSexp::Logical(value) => logical_to_yaml(value),
        TypedSexp::Integer(value) => integer_to_yaml(value),
        TypedSexp::Real(value) => real_to_yaml(value),
        TypedSexp::String(value) => character_to_yaml(value),
        TypedSexp::List(value) => list_to_yaml(robj, value),
        other => Err(api_other(format!(
            "Unsupported R type {rtype} for YAML conversion",
            rtype = typed_name(&other)
        ))),
    }?;
    apply_tag_if_present(robj, node)
}

fn typed_name(value: &TypedSexp) -> &'static str {
    match value {
        TypedSexp::Null(_) => "Null",
        TypedSexp::Logical(_) => "Logicals",
        TypedSexp::Integer(_) => "Integers",
        TypedSexp::Real(_) => "Doubles",
        TypedSexp::String(_) => "Strings",
        TypedSexp::List(_) => "List",
        TypedSexp::Function(_) => "Function",
        _ => "Other",
    }
}

fn logical_to_yaml(robj: LogicalSexp) -> Fallible<Yaml<'static>> {
    let slice = robj.as_slice_raw();
    if let [value] = slice {
        return Ok(if value.is_na() {
            Yaml::Value(Scalar::Null)
        } else {
            Yaml::Value(Scalar::Boolean(*value != 0))
        });
    }
    let mut values = Vec::with_capacity(slice.len());
    for value in slice {
        if value.is_na() {
            values.push(Yaml::Value(Scalar::Null));
        } else {
            values.push(Yaml::Value(Scalar::Boolean(*value != 0)));
        }
    }
    Ok(Yaml::Sequence(values))
}

fn integer_to_yaml(robj: IntegerSexp) -> Fallible<Yaml<'static>> {
    let slice = robj.as_slice();
    if let [value] = slice {
        return Ok(if value.is_na() {
            Yaml::Value(Scalar::Null)
        } else {
            Yaml::Value(Scalar::Integer(*value as i64))
        });
    }
    let mut values = Vec::with_capacity(slice.len());
    for value in slice {
        if value.is_na() {
            values.push(Yaml::Value(Scalar::Null));
        } else {
            values.push(Yaml::Value(Scalar::Integer(*value as i64)));
        }
    }
    Ok(Yaml::Sequence(values))
}

fn real_to_yaml(robj: RealSexp) -> Fallible<Yaml<'static>> {
    let slice = robj.as_slice();
    if let [value] = slice {
        return Ok(if value.is_na() {
            Yaml::Value(Scalar::Null)
        } else {
            Yaml::Value(Scalar::FloatingPoint((*value).into()))
        });
    }
    let mut values = Vec::with_capacity(slice.len());
    for value in slice {
        if value.is_na() {
            values.push(Yaml::Value(Scalar::Null));
        } else {
            values.push(Yaml::Value(Scalar::FloatingPoint((*value).into())));
        }
    }
    Ok(Yaml::Sequence(values))
}

fn character_to_yaml(robj: StringSexp) -> Fallible<Yaml<'static>> {
    if robj.len() == 1 {
        let value = r_ext::string_elt(&robj, 0)?;
        return Ok(if value.is_na() {
            Yaml::Value(Scalar::Null)
        } else {
            Yaml::Value(Scalar::String(Cow::Borrowed(value)))
        });
    }
    let mut values = Vec::with_capacity(robj.len());
    for i in 0..robj.len() {
        let value = r_ext::string_elt(&robj, i)?;
        if value.is_na() {
            values.push(Yaml::Value(Scalar::Null));
        } else {
            values.push(Yaml::Value(Scalar::String(Cow::Borrowed(value))));
        }
    }
    Ok(Yaml::Sequence(values))
}

fn has_tag(node: &Yaml) -> bool {
    match node {
        Yaml::Tagged(..) => true,
        Yaml::Sequence(items) => items.iter().any(has_tag),
        Yaml::Mapping(map) => map.iter().any(|(k, v)| has_tag(k) || has_tag(v)),
        _ => false,
    }
}

fn duplicate_key(index: usize) -> savvy::Error {
    api_other(format!(
        "Duplicate mapping key at `yaml_keys` position {}",
        index + 1
    ))
}

// Explicit tags must survive emission, but can change key identity on input.
// Resolve just the keys with the same loader as parse_yaml(), e.g. !!str x and x.
fn check_tagged_keys(mapping: &Mapping) -> Fallible<()> {
    if !mapping.keys().any(has_tag) {
        return Ok(());
    }
    let mut text = String::new();
    YamlEmitter::new(&mut text)
        .dump_docs(mapping.keys())
        .map_err(|err| api_other(err.to_string()))?;
    let handlers = Default::default();
    let keys = load_yaml_documents(Parser::new_from_str(&text), true, &handlers)?;
    let mut seen = HashSet::with_capacity(keys.len());
    for (i, key) in keys.into_iter().enumerate() {
        if !seen.insert(key) {
            return Err(duplicate_key(i));
        }
    }
    Ok(())
}

fn list_to_yaml(robj: &Sexp, list: ListSexp) -> Fallible<Yaml<'static>> {
    if let Some(keys_attr) = r_ext::get_attrib_sym(robj, r_ext::sym_yaml_keys()) {
        let keys = ListSexp::try_from(keys_attr)
            .map_err(|_| api_other("`yaml_keys` attribute must be a list"))?;
        if keys.len() != list.len() {
            return Err(api_other(
                "`yaml_keys` attribute must have the same length as the list",
            ));
        }
        let mut mapping = Mapping::with_capacity(list.len());
        for i in 0..list.len() {
            let value = unsafe { list.get_by_index_unchecked(i) };
            let key = unsafe { keys.get_by_index_unchecked(i) };
            if mapping
                .insert(robj_to_yaml(&key)?, robj_to_yaml(&value)?)
                .is_some()
            {
                // An invalid tagged scalar takes precedence over a repeated key.
                check_tagged_keys(&mapping)?;
                return Err(duplicate_key(i));
            }
        }
        check_tagged_keys(&mapping)?;
        return Ok(Yaml::Mapping(mapping));
    }

    match r_ext::names(robj)? {
        Some(names) => {
            let mut mapping = Mapping::with_capacity(list.len());
            for i in 0..list.len() {
                let value = unsafe { list.get_by_index_unchecked(i) };
                let name = r_ext::string_elt(&names, i)?;
                let key = if name.is_na() {
                    Yaml::Value(Scalar::Null)
                } else {
                    Yaml::Value(Scalar::String(Cow::Borrowed(name)))
                };
                if mapping.insert(key, robj_to_yaml(&value)?).is_some() {
                    let duplicate = if name.is_na() {
                        String::from("null")
                    } else if name.is_empty() {
                        String::from("(empty string)")
                    } else {
                        name.to_string()
                    };
                    return Err(api_other(format!(
                        "Duplicate mapping key `{duplicate}`; list names must be unique"
                    )));
                }
            }
            Ok(Yaml::Mapping(mapping))
        }
        None => {
            let mut seq = Vec::with_capacity(list.len());
            for i in 0..list.len() {
                let value = unsafe { list.get_by_index_unchecked(i) };
                seq.push(robj_to_yaml(&value)?);
            }
            Ok(Yaml::Sequence(seq))
        }
    }
}

fn apply_tag_if_present(robj: &Sexp, node: Yaml<'static>) -> Fallible<Yaml<'static>> {
    let Some(attr) = r_ext::get_attrib_sym(robj, r_ext::sym_yaml_tag()) else {
        return Ok(node);
    };
    let tag = r_ext::as_string_scalar(&attr)?.ok_or_else(|| {
        api_other(
            "Invalid `yaml_tag` attribute: expected a single, non-missing string. Must not be NA",
        )
    })?;
    let tag = tag.trim();
    if tag.is_empty() {
        return Ok(node);
    }

    if matches!(tag, "!!" | YAML_PREFIX) {
        return Err(api_other(format!("Invalid YAML tag `{tag}`")));
    }

    // Tag's Display implementation writes the initial `!`.
    let suffix = if let Some(name) = tag.strip_prefix('!') {
        name.to_string()
    } else if let Some(name) = tag.strip_prefix(YAML_PREFIX) {
        format!("!{name}")
    } else {
        format!("<{tag}>")
    };
    let tag = Tag {
        handle: "!".to_string(),
        suffix,
    };
    let kind = match node {
        Yaml::Sequence(_) => "sequence",
        Yaml::Mapping(_) => "mapping",
        _ => "scalar",
    };
    if let Some(name) = tag.suffix.strip_prefix('!').filter(|s| !s.contains('%')) {
        crate::check_core_tag(name, kind)?;
    } else if tag.suffix.starts_with(['!', '<']) {
        // Let Saphyr resolve verbatim and escaped tags. A tag alone is
        // an empty scalar, so check its resolved name against the real node.
        for item in Parser::new_from_str(&tag.to_string()) {
            let (event, _) = item.map_err(|err| api_other(format!("Invalid YAML tag: {err}")))?;
            if let Event::Scalar(_, _, _, mut parsed) = event {
                crate::yaml_to_r::normalize_tag(&mut parsed, kind)?;
            }
        }
    }
    Ok(Yaml::Tagged(Cow::Owned(tag), Box::new(node)))
}

pub(crate) fn format_yaml_impl(
    value: &Sexp,
    multi: bool,
    width: Option<usize>,
) -> Fallible<String> {
    if multi {
        let list = ListSexp::try_from(Sexp(value.0))
            .map_err(|_| api_other("`value` must be a list when `multi = TRUE`"))?;
        if r_ext::names(value)?.is_some() {
            return Err(api_other(
                "`value` must be an unnamed list when `multi = TRUE` (names must be NULL)",
            ));
        }
        let mut docs = Vec::with_capacity(list.len());
        for i in 0..list.len() {
            let doc = unsafe { list.get_by_index_unchecked(i) };
            docs.push(robj_to_yaml(&doc)?);
        }
        emit_yaml_documents(&docs, true, width)
    } else {
        robj_to_yaml(value).and_then(|yaml| emit_yaml_documents(&[yaml], false, width))
    }
}

pub(crate) fn write_yaml_impl(
    value: &Sexp,
    path: Option<&str>,
    multi: bool,
    width: Option<usize>,
    append: bool,
) -> Fallible<()> {
    let mut output = format_yaml_impl(value, multi, width)?;
    // `dump_docs()` ends multi-doc streams with a trailing newline; `dump()` does not.
    if !multi {
        output.push('\n');
    }
    if let Some(path) = path {
        let result = if append {
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut file| file.write_all(output.as_bytes()))
        } else {
            fs::write(path, &output)
        };
        result.map_err(|err| api_other(format!("Failed to write `{path}`: {err}")))?;
    } else {
        write_to_r_stdout(output)?;
    }
    Ok(())
}
