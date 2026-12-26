use crate::r_ext;
use crate::{api_other, Fallible};
use savvy::{FunctionSexp, ListSexp, NotAvailableValue, Sexp};
use std::collections::HashMap;

pub(crate) type HandlerRegistry<'a> = HashMap<&'a str, FunctionSexp>;

pub(crate) fn from_robj(handlers: &Sexp) -> Fallible<HandlerRegistry<'_>> {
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
        if name
            .split_once(['!', ':'])
            .is_none_or(|(_, suffix)| suffix.is_empty())
        {
            return Err(api_other("`handlers` names must be valid YAML tag strings"));
        }
        let value = unsafe { list.get_by_index_unchecked(i) };
        let handler = FunctionSexp::try_from(value).map_err(|_| {
            api_other(format!(
                "Handler `{name}` must be a function (closure or primitive)"
            ))
        })?;
        if registry.insert(name, handler).is_some() {
            return Err(api_other(format!(
                "Duplicate handler `{name}`; handler names must be unique"
            )));
        }
    }
    Ok(registry)
}
