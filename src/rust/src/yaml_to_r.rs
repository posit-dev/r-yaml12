use crate::handlers::HandlerRegistry;
use crate::r_ext::{self, PreservedSexp};
use crate::{api_other, Fallible};
use saphyr::{Mapping, Scalar, Tag, Yaml, YamlLoader};
use saphyr_parser::{Event, Input, Parser, ScalarStyle, Span, SpannedEventReceiver};
use savvy::{
    NotAvailableValue, OwnedIntegerSexp, OwnedListSexp, OwnedLogicalSexp, OwnedRealSexp, Sexp,
    StringSexp,
};
use savvy_ffi as ffi;
use std::{
    borrow::Cow,
    fs,
    mem::{self, MaybeUninit},
};

fn yaml_to_robj(node: &mut Yaml, simplify: bool, handlers: &HandlerRegistry<'_>) -> Fallible<Sexp> {
    match node {
        Yaml::Value(scalar) => scalar_to_robj(scalar),
        Yaml::Tagged(tag, inner) => convert_tagged(&tag.suffix, inner, simplify, handlers),
        Yaml::Sequence(seq) => sequence_to_robj(seq, simplify, handlers),
        Yaml::Mapping(map) => mapping_to_robj(map, simplify, handlers),
        Yaml::BadValue => Err(api_other("Encountered an invalid YAML scalar value")),
        Yaml::Alias(_) | Yaml::Representation(..) => {
            unreachable!("Saphyr resolves aliases and scalars during loading")
        }
    }
}

fn scalar_to_robj(scalar: &Scalar) -> Fallible<Sexp> {
    match scalar {
        Scalar::Null => Ok(r_ext::null()),
        Scalar::Boolean(value) => r_ext::logical_scalar(*value),
        Scalar::Integer(value) => {
            if let Ok(v) = i32::try_from(*value) {
                r_ext::integer_scalar(v)
            } else {
                r_ext::real_scalar(*value as f64)
            }
        }
        Scalar::FloatingPoint(value) => r_ext::real_scalar(value.into_inner()),
        Scalar::String(value) => r_ext::string_scalar(value.as_ref()),
    }
}

fn scalar_to_list_element<'a>(scalar: &'a Scalar<'_>) -> Fallible<r_ext::ListElement<'a>> {
    Ok(match scalar {
        Scalar::Null => r_ext::ListElement::null(),
        Scalar::Boolean(value) => r_ext::ListElement::logical(*value),
        Scalar::Integer(value) => match i32::try_from(*value) {
            Ok(value) => r_ext::ListElement::integer(value),
            Err(_) => r_ext::ListElement::real(*value as f64),
        },
        Scalar::FloatingPoint(value) => r_ext::ListElement::real(value.into_inner()),
        Scalar::String(value) => return r_ext::ListElement::string(value.as_ref()),
    })
}

fn prepare_list_element(
    node: &mut Yaml,
    index: usize,
    length: usize,
    simplify: bool,
    handlers: &HandlerRegistry<'_>,
    target: &mut Option<OwnedListSexp>,
) -> Fallible<bool> {
    if matches!(node, Yaml::Value(_)) {
        return Ok(true);
    }

    if target.is_none() {
        *target = Some(OwnedListSexp::new(length, false)?);
    }
    let value = yaml_to_robj(node, simplify, handlers)?;
    target.as_mut().unwrap().set_value(index, value)?;
    // The R value is rooted now; retain only a marker for the final batch.
    *node = Yaml::BadValue;
    Ok(false)
}

fn prepared_list_element<'a>(node: &'a Yaml<'_>) -> Fallible<r_ext::ListElement<'a>> {
    match node {
        Yaml::Value(scalar) => scalar_to_list_element(scalar),
        _ => Ok(r_ext::ListElement::skip()),
    }
}

fn materialize_node_list(
    nodes: &mut [Yaml],
    simplify: bool,
    handlers: &HandlerRegistry<'_>,
) -> Fallible<Sexp> {
    let length = nodes.len();
    let mut target = None;
    let mut has_immediate = false;
    for (index, node) in nodes.iter_mut().enumerate() {
        has_immediate |=
            prepare_list_element(node, index, length, simplify, handlers, &mut target)?;
    }
    if !has_immediate {
        if let Some(target) = target.take() {
            return Ok(target.into());
        }
    }
    let elements = nodes
        .iter()
        .map(prepared_list_element)
        .collect::<Fallible<Vec<_>>>()?;
    r_ext::materialize_list(target.as_ref(), &elements, None)
}

fn sequence_to_robj(
    seq: &mut [Yaml],
    simplify_seqs: bool,
    handlers: &HandlerRegistry<'_>,
) -> Fallible<Sexp> {
    #[derive(Copy, Clone, PartialEq, Eq)]
    enum RVectorType {
        List,
        Logical,
        Integer,
        Double,
        Character,
    }

    let mut out_type = RVectorType::List;
    let mut simplify = simplify_seqs;

    if !simplify_seqs {
        return materialize_node_list(seq, simplify_seqs, handlers);
    }

    // iterate over the vec once to see if we can simplify, fail early/fast if not
    for node in seq.iter() {
        match node {
            Yaml::Tagged(_, _) => {
                simplify = false;
                break;
            }
            Yaml::Value(scalar_type) => {
                let this_kind = match scalar_type {
                    Scalar::Null => RVectorType::List,
                    Scalar::Boolean(_) => RVectorType::Logical,
                    Scalar::Integer(_) => RVectorType::Integer,
                    Scalar::FloatingPoint(_) => RVectorType::Double,
                    Scalar::String(_) => RVectorType::Character,
                };

                if this_kind == out_type || matches!(scalar_type, Scalar::Null) {
                    continue;
                }
                if this_kind == RVectorType::Double && out_type == RVectorType::Integer {
                    out_type = RVectorType::Double;
                    continue;
                }
                if let Scalar::Integer(i) = scalar_type {
                    if out_type == RVectorType::Double {
                        continue;
                    }
                    if i32::try_from(*i).is_err() {
                        out_type = RVectorType::Double;
                        continue;
                    }
                }
                if out_type == RVectorType::List {
                    out_type = this_kind;
                    continue;
                }
                simplify = false;
                break;
            }
            _ => {
                simplify = false;
                break;
            }
        }
    }

    if simplify {
        match out_type {
            RVectorType::Logical => {
                return simplified_logical_sequence_to_robj(seq);
            }
            RVectorType::Integer => {
                return simplified_integer_sequence_to_robj(seq);
            }
            RVectorType::Double => {
                return simplified_double_sequence_to_robj(seq);
            }
            RVectorType::Character => {
                let values: Vec<_> = seq
                    .iter()
                    .map(|node| match node {
                        Yaml::Value(Scalar::String(value)) => r_ext::string_data(value.as_ref()),
                        Yaml::Value(Scalar::Null) => r_ext::string_data(<&str>::na()),
                        _ => unreachable!("expected only strings or nulls"),
                    })
                    .collect::<Fallible<Vec<_>>>()?;
                return r_ext::materialize_string_vector(&values);
            }
            RVectorType::List => {}
        }
    }

    // can't simplify, return a list
    materialize_node_list(seq, simplify_seqs, handlers)
}

fn simplified_logical_sequence_to_robj(seq: &[Yaml]) -> Fallible<Sexp> {
    // SAFETY: `sequence_to_robj()` calls this only after checking this same
    // sequence contains only booleans and nulls. After allocation succeeds, the
    // loop writes exactly one initialized value to every slot before return.
    let out = unsafe {
        let out = OwnedLogicalSexp::new_without_init(seq.len())?;
        let slots = std::slice::from_raw_parts_mut(
            ffi::LOGICAL(out.inner()).cast::<MaybeUninit<i32>>(),
            seq.len(),
        );
        for (slot, node) in slots.iter_mut().zip(seq) {
            let value = match node {
                Yaml::Value(Scalar::Boolean(b)) => *b as i32,
                Yaml::Value(Scalar::Null) => i32::na(),
                _ => unreachable!("expected only booleans or nulls"),
            };
            MaybeUninit::write(slot, value);
        }
        out
    };
    Ok(out.into())
}

fn simplified_integer_sequence_to_robj(seq: &[Yaml]) -> Fallible<Sexp> {
    // SAFETY: `sequence_to_robj()` calls this only after checking this same
    // sequence contains only i32-representable integers and nulls. After
    // allocation succeeds, the loop writes every slot before return.
    let out = unsafe {
        let out = OwnedIntegerSexp::new_without_init(seq.len())?;
        let slots = std::slice::from_raw_parts_mut(
            ffi::INTEGER(out.inner()).cast::<MaybeUninit<i32>>(),
            seq.len(),
        );
        for (slot, node) in slots.iter_mut().zip(seq) {
            let value = match node {
                Yaml::Value(Scalar::Integer(value)) => *value as i32,
                Yaml::Value(Scalar::Null) => i32::na(),
                _ => unreachable!("expected only integers or nulls"),
            };
            MaybeUninit::write(slot, value);
        }
        out
    };
    Ok(out.into())
}

fn simplified_double_sequence_to_robj(seq: &[Yaml]) -> Fallible<Sexp> {
    // SAFETY: `sequence_to_robj()` calls this only after checking this same
    // sequence contains only doubles, integers, and nulls. After allocation
    // succeeds, the loop writes every slot before return.
    let out = unsafe {
        let out = OwnedRealSexp::new_without_init(seq.len())?;
        let slots = std::slice::from_raw_parts_mut(
            ffi::REAL(out.inner()).cast::<MaybeUninit<f64>>(),
            seq.len(),
        );
        for (slot, node) in slots.iter_mut().zip(seq) {
            let value = match node {
                Yaml::Value(Scalar::FloatingPoint(value)) => value.into_inner(),
                Yaml::Value(Scalar::Integer(value)) => *value as f64,
                Yaml::Value(Scalar::Null) => f64::na(),
                _ => unreachable!("expected only doubles, integers, or nulls"),
            };
            MaybeUninit::write(slot, value);
        }
        out
    };
    Ok(out.into())
}

enum PreparedKey<'input> {
    Yaml(Yaml<'input>),
    Handled {
        name: Option<&'static str>,
        value: PreservedSexp,
    },
}

fn mapping_to_robj(
    map: &mut Mapping,
    simplify: bool,
    handlers: &HandlerRegistry<'_>,
) -> Fallible<Sexp> {
    let len = map.len();

    let mut entries = Vec::with_capacity(len);
    let mut value_target = None;

    // Resolve keys while consuming the mapping to avoid cloning them.
    for (i, (mut key, mut value)) in mem::take(map).into_iter().enumerate() {
        // If the key is tagged and a handler exists, apply it to the key itself.
        // Keep the handled value alive so we can borrow its string data when
        // constructing R names without allocating.
        let key = if let Yaml::Tagged(tag, node) = &mut key {
            if let Some(handler) = handlers.get(tag.suffix.as_str()) {
                let value = yaml_to_robj(node.as_mut(), simplify, handlers)?;
                let value = PreservedSexp::new(r_ext::call1(handler, value)?);
                let name = name_if_bare_string(&value.value())?;
                PreparedKey::Handled { name, value }
            } else {
                PreparedKey::Yaml(key)
            }
        } else {
            PreparedKey::Yaml(key)
        };

        prepare_list_element(&mut value, i, len, simplify, handlers, &mut value_target)?;
        entries.push((key, value));
    }

    // 2nd pass: build names and list elements together.
    // String mapping keys should contribute regular R names. `needs_yaml_keys_attr`
    // tracks whether we must attach the `yaml_keys` attribute because at least
    // one key cannot be represented purely by R names: either a non-string key,
    // or a string key carrying a non-canonical (informative) tag. Canonical
    // core string tags are treated as "no information" for this purpose.
    let mut needs_yaml_keys_attr = false;
    let mut names = Vec::with_capacity(len);
    let mut elements = Vec::with_capacity(len);
    for (key, value) in &entries {
        match key {
            PreparedKey::Handled {
                name: Some(name), ..
            } => names.push(r_ext::string_data(name)?),
            PreparedKey::Yaml(Yaml::Value(Scalar::String(name))) => {
                names.push(r_ext::string_data(name.as_ref())?);
            }
            _ => {
                names.push(r_ext::string_data("")?);
                needs_yaml_keys_attr = true;
            }
        }
        elements.push(prepared_list_element(value)?);
    }
    if needs_yaml_keys_attr && value_target.is_none() {
        value_target = Some(OwnedListSexp::new(len, false)?);
    }
    let list = r_ext::materialize_list(value_target.as_ref(), &elements, Some(&names))?;

    if !needs_yaml_keys_attr {
        return Ok(list);
    }

    drop(elements);
    drop(names);

    let mut keys_target = Some(OwnedListSexp::new(len, false)?);
    let mut key_elements = Vec::with_capacity(len);
    for (i, (key, _)) in entries.iter_mut().enumerate() {
        let element = match key {
            PreparedKey::Handled {
                name: Some(name), ..
            } => r_ext::ListElement::string(name)?,
            PreparedKey::Handled { value, .. } => {
                keys_target.as_mut().unwrap().set_value(i, value.value())?;
                r_ext::ListElement::skip()
            }
            PreparedKey::Yaml(key) => {
                prepare_list_element(key, i, len, simplify, handlers, &mut keys_target)?;
                prepared_list_element(key)?
            }
        };
        key_elements.push(element);
    }

    let yaml_keys = r_ext::materialize_list(keys_target.as_ref(), &key_elements, None)?;
    let mut list = list;
    r_ext::set_attrib_sym(&mut list, r_ext::sym_yaml_keys(), yaml_keys)?;
    Ok(list)
}

fn name_if_bare_string(robj: &Sexp) -> Fallible<Option<&'static str>> {
    let Some(name) = r_ext::as_string_scalar(robj)? else {
        return Ok(None);
    };
    Ok((!r_ext::has_attributes(robj)).then_some(name))
}

fn convert_tagged(
    tag: &str,
    node: &mut Yaml,
    simplify: bool,
    handlers: &HandlerRegistry<'_>,
) -> Fallible<Sexp> {
    let value = yaml_to_robj(node, simplify, handlers)?;
    if let Some(handler) = handlers.get(tag) {
        return r_ext::call1(handler, value);
    }

    let value_guard = PreservedSexp::new(value);
    let tag_value = PreservedSexp::new(r_ext::string_scalar(tag)?);
    let mut value = value_guard.value();
    r_ext::set_attrib_sym(&mut value, r_ext::sym_yaml_tag(), tag_value.value())?;
    Ok(value)
}

fn wrap_unsupported(err: savvy::Error) -> savvy::Error {
    match err {
        savvy::Error::Aborted(token) => savvy::Error::Aborted(token),
        other => api_other(format!("Unsupported YAML: {other}")),
    }
}

const YAML_PREFIX: &str = "tag:yaml.org,2002:";

// Let Saphyr resolve built-in tags before comparing keys. Keep all other
// tags in verbatim form so Saphyr preserves them and R sees the full name.
fn normalize_tag(tag: &mut Tag) {
    if tag.handle.is_empty() && tag.suffix.starts_with(YAML_PREFIX) {
        tag.handle.push_str(YAML_PREFIX);
        tag.suffix.drain(..YAML_PREFIX.len());
    }
    if tag.is_yaml_core_schema()
        && matches!(
            tag.suffix.as_str(),
            "str" | "null" | "bool" | "int" | "float" | "seq" | "map"
        )
    {
        return;
    }
    tag.suffix.insert_str(0, &tag.handle);
    tag.handle.clear();
}

#[derive(Default)]
struct Loader<'input> {
    yaml: YamlLoader<'input, Yaml<'input>>,
    invalid_scalar: bool,
}

impl<'input> SpannedEventReceiver<'input> for Loader<'input> {
    fn on_event(&mut self, mut event: Event<'input>, span: Span) {
        if self.invalid_scalar || self.yaml.error().is_some() {
            return;
        }
        match &mut event {
            Event::Scalar(value, style, _, Some(tag)) => {
                normalize_tag(tag.to_mut());
                if !tag.is_yaml_core_schema() {
                    // Custom handlers receive the original text, even for !tag 123.
                    *style = ScalarStyle::SingleQuoted;
                } else if *style == ScalarStyle::Plain {
                    if tag.suffix == "null" && value.is_empty() {
                        *value = Cow::Borrowed("~");
                    }
                    // Saphyr 0.4.1 mistakes a BadValue key for a missing key
                    // and shifts the following entries. Fixed upstream in 271488c.
                    if Scalar::parse_from_cow_and_metadata(Cow::Borrowed(value), *style, Some(tag))
                        .is_none()
                    {
                        self.invalid_scalar = true;
                        return;
                    }
                }
            }
            Event::SequenceStart(_, Some(tag)) | Event::MappingStart(_, Some(tag)) => {
                normalize_tag(tag.to_mut());
            }
            _ => {}
        }
        self.yaml.on_event(event, span);
    }
}

fn load_yaml_documents<'input>(
    mut parser: Parser<'input, impl Input>,
    multi: bool,
) -> Fallible<Vec<Yaml<'input>>> {
    let mut loader = Loader::default();
    parser
        .load(&mut loader, multi)
        .map_err(|err| api_other(format!("YAML parse error: {err}")))?;
    if let Some(err) = loader.yaml.error() {
        return Err(api_other(format!("YAML parse error: {err}")));
    }
    if loader.invalid_scalar {
        return Err(api_other(
            "Unsupported YAML: Encountered an invalid YAML scalar value",
        ));
    }
    Ok(loader.yaml.into_documents())
}

pub(crate) fn parse_yaml_impl(
    text: StringSexp,
    multi: bool,
    simplify: bool,
    handlers: Sexp,
) -> Fallible<Sexp> {
    let handlers = &crate::handlers::from_robj(&handlers)?;

    match text.len() {
        0 => Ok(r_ext::null()),
        1 => {
            let first = r_ext::string_elt(&text, 0)?;
            if first.is_na() {
                return Err(api_other("`text` must not contain NA strings"));
            }
            let docs = load_yaml_documents(Parser::new_from_str(first), multi)?;
            docs_to_robj(docs, multi, simplify, handlers)
        }
        _ => {
            let joined_iter = joined_lines_iter(&text)?;
            let docs = load_yaml_documents(Parser::new_from_iter(joined_iter), multi)?;
            docs_to_robj(docs, multi, simplify, handlers)
        }
    }
}

fn docs_to_robj(
    mut docs: Vec<Yaml<'_>>,
    multi: bool,
    simplify: bool,
    handlers: &HandlerRegistry<'_>,
) -> Fallible<Sexp> {
    if multi {
        materialize_node_list(&mut docs, simplify, handlers).map_err(wrap_unsupported)
    } else {
        match docs.first_mut() {
            Some(doc) => yaml_to_robj(doc, simplify, handlers).map_err(wrap_unsupported),
            None => Ok(r_ext::null()),
        }
    }
}

fn joined_lines_iter(text: &StringSexp) -> Fallible<JoinedLinesIter> {
    let mut lines = Vec::with_capacity(text.len());
    for i in 0..text.len() {
        let line = r_ext::string_elt(text, i)?;
        if line.is_na() {
            return Err(api_other("`text` must not contain NA strings"));
        }
        lines.push(line);
    }
    Ok(JoinedLinesIter::new(lines))
}

struct JoinedLinesIter {
    lines: Vec<&'static str>,
    index: usize,
    current: std::str::Chars<'static>,
}

impl JoinedLinesIter {
    fn new(lines: Vec<&'static str>) -> Self {
        let current = lines.first().copied().unwrap_or("").chars();
        Self {
            lines,
            index: 1,
            current,
        }
    }
}

impl Iterator for JoinedLinesIter {
    type Item = char;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(ch) = self.current.next() {
            return Some(ch);
        }
        if self.index < self.lines.len() {
            self.current = self.lines[self.index].chars();
            self.index += 1;
            return Some('\n');
        }
        None
    }
}

pub(crate) fn read_yaml_impl(
    path: &str,
    multi: bool,
    simplify: bool,
    handlers: Sexp,
) -> Fallible<Sexp> {
    let handlers = &crate::handlers::from_robj(&handlers)?;

    let contents = fs::read_to_string(path)
        .map_err(|err| api_other(format!("Failed to read `{path}`: {err}")))?;
    let docs = load_yaml_documents(Parser::new_from_str(&contents), multi)?;
    docs_to_robj(docs, multi, simplify, handlers)
}
