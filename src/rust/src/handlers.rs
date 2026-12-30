use crate::r_ext;
use crate::{Fallible, SCALAR_TAGS, YAML_PREFIX, api_other};
use saphyr::Tag;
use savvy::{FunctionSexp, ListSexp, NotAvailableValue, Sexp};
use std::collections::HashMap;

pub(crate) type HandlerRegistry = HashMap<Tag, FunctionSexp>;

pub(crate) fn from_robj(handlers: &Sexp) -> Fallible<HandlerRegistry> {
    if handlers.is_null() {
        return Ok(HashMap::new());
    }
    let invalid_list = || api_other("`handlers` must be a named list of functions");
    let list = ListSexp::try_from(Sexp(handlers.0)).map_err(|_| invalid_list())?;
    if list.is_empty() {
        return Ok(HashMap::new());
    }

    let names = r_ext::names(handlers)?.ok_or_else(invalid_list)?;
    let mut registry = HashMap::with_capacity(list.len());
    for i in 0..list.len() {
        let name = r_ext::string_elt(&names, i)?;
        if name.is_na() || name.is_empty() {
            return Err(invalid_list());
        }
        let value = unsafe { list.get_by_index_unchecked(i) };
        let handler = FunctionSexp::try_from(value).map_err(|_| {
            api_other(format!(
                "Handler `{name}` must be a function (closure or primitive)"
            ))
        })?;
        // Reserve !! shorthand for built-in scalars. Bare names like
        // int still match custom tags like !<int>.
        let scalar = name
            .strip_prefix("!!")
            .or_else(|| name.strip_prefix(YAML_PREFIX));
        let (handle, suffix) = match scalar {
            Some(kind) if SCALAR_TAGS.contains(&kind) => (YAML_PREFIX, kind),
            _ => ("", name),
        };
        let tag = Tag {
            handle: handle.into(),
            suffix: suffix.into(),
        };
        if registry.insert(tag, handler).is_some() {
            return Err(api_other(format!(
                "Duplicate handler `{name}`. Register only one handler per tag."
            )));
        }
    }
    Ok(registry)
}
