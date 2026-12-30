use crate::handlers::HandlerRegistry;
use crate::r_ext::{self, PreservedSexp};
use crate::{Fallible, YAML_PREFIX, api_other};
use saphyr::{Mapping, Scalar, Tag, Yaml, YamlLoader};
use saphyr_parser::{Event, Input, Parser, ScalarStyle, SpannedEventReceiver};
use savvy::{
    NotAvailableValue, OwnedIntegerSexp, OwnedListSexp, OwnedLogicalSexp, OwnedRealSexp, Sexp,
    StringSexp,
};
use std::{borrow::Cow, fs, mem};

fn yaml_to_robj(node: &mut Yaml, simplify: bool, handlers: &HandlerRegistry) -> Fallible<Sexp> {
    match node {
        Yaml::Value(scalar) => scalar_to_robj(scalar),
        Yaml::Tagged(tag, inner) => convert_tagged(tag, inner, simplify, handlers),
        Yaml::Sequence(seq) => sequence_to_robj(seq, simplify, handlers),
        Yaml::Mapping(map) => mapping_to_robj(map, simplify, handlers),
        Yaml::BadValue => Err(api_other("Encountered an invalid YAML scalar value")),
        Yaml::Representation(text, _, Some(tag)) => {
            r_ext::call1(&handlers[tag.as_ref()], r_ext::string_scalar(text)?)
        }
        Yaml::Alias(_) | Yaml::Representation(..) => unreachable!("unexpected unresolved node"),
    }
}

fn r_integer(value: i64) -> Option<i32> {
    // R reserves the smallest i32 for NA_integer_.
    i32::try_from(value).ok().filter(|x| !x.is_na())
}

fn scalar_to_robj(scalar: &Scalar) -> Fallible<Sexp> {
    match scalar {
        Scalar::Null => Ok(r_ext::null()),
        Scalar::Boolean(value) => r_ext::logical_scalar(*value),
        Scalar::Integer(value) => match r_integer(*value) {
            Some(value) => r_ext::integer_scalar(value),
            None => r_ext::real_scalar(*value as f64),
        },
        Scalar::FloatingPoint(value) => r_ext::real_scalar(value.into_inner()),
        Scalar::String(value) => r_ext::string_scalar(value.as_ref()),
    }
}

fn scalar_to_list_element<'a>(scalar: &'a Scalar<'_>) -> Fallible<r_ext::ListElement<'a>> {
    Ok(match scalar {
        Scalar::Null => r_ext::ListElement::null(),
        Scalar::Boolean(value) => r_ext::ListElement::logical(*value),
        Scalar::Integer(value) => match r_integer(*value) {
            Some(value) => r_ext::ListElement::integer(value),
            None => r_ext::ListElement::real(*value as f64),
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
    handlers: &HandlerRegistry,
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
    handlers: &HandlerRegistry,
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
    simplify: bool,
    handlers: &HandlerRegistry,
) -> Fallible<Sexp> {
    if !simplify {
        return materialize_node_list(seq, simplify, handlers);
    }

    #[derive(Copy, Clone, PartialEq)]
    enum RVectorType {
        Logical,
        Integer,
        Double,
        Character,
    }
    use RVectorType::*;

    // Only numeric types can mix. Nulls become NA in a typed vector.
    let mut kind = None;
    for node in seq.iter() {
        let current = match node {
            Yaml::Value(Scalar::Null) => continue,
            Yaml::Value(Scalar::Boolean(_)) => Logical,
            Yaml::Value(Scalar::Integer(i)) if r_integer(*i).is_some() => Integer,
            Yaml::Value(Scalar::Integer(_) | Scalar::FloatingPoint(_)) => Double,
            Yaml::Value(Scalar::String(_)) => Character,
            _ => return materialize_node_list(seq, simplify, handlers),
        };
        kind = match (kind, current) {
            (None, _) => Some(current),
            (Some(previous), _) if previous == current => kind,
            (Some(Integer), Double) | (Some(Double), Integer) => Some(Double),
            _ => return materialize_node_list(seq, simplify, handlers),
        };
    }

    match kind {
        None => materialize_node_list(seq, simplify, handlers),
        Some(Logical) => {
            let mut out = OwnedLogicalSexp::new(seq.len())?;
            for (i, node) in seq.iter().enumerate() {
                match node {
                    Yaml::Value(Scalar::Boolean(b)) => out.set_elt(i, *b)?,
                    Yaml::Value(Scalar::Null) => out.set_na(i)?,
                    _ => unreachable!(),
                }
            }
            Ok(out.into())
        }
        Some(Integer) => Ok(
            OwnedIntegerSexp::try_from_iter(seq.iter().map(|node| match node {
                Yaml::Value(Scalar::Integer(i)) => *i as i32,
                Yaml::Value(Scalar::Null) => i32::na(),
                _ => unreachable!(),
            }))?
            .into(),
        ),
        Some(Double) => Ok(
            OwnedRealSexp::try_from_iter(seq.iter().map(|node| match node {
                Yaml::Value(Scalar::FloatingPoint(x)) => x.into_inner(),
                Yaml::Value(Scalar::Integer(i)) => *i as f64,
                Yaml::Value(Scalar::Null) => f64::na(),
                _ => unreachable!(),
            }))?
            .into(),
        ),
        Some(Character) => {
            let values = seq
                .iter()
                .map(|node| match node {
                    Yaml::Value(Scalar::String(value)) => r_ext::string_data(value.as_ref()),
                    Yaml::Value(Scalar::Null) => r_ext::string_data(<&str>::na()),
                    _ => unreachable!(),
                })
                .collect::<Fallible<Vec<_>>>()?;
            r_ext::materialize_string_vector(&values)
        }
    }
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
    handlers: &HandlerRegistry,
) -> Fallible<Sexp> {
    let len = map.len();

    let mut entries = Vec::with_capacity(len);
    let mut value_target = None;

    // Resolve keys while consuming the mapping to avoid cloning them.
    for (i, (mut key, mut value)) in mem::take(map).into_iter().enumerate() {
        // Apply handlers to keys just as we do for values.
        // Keep the handled value alive so we can borrow its string data when
        // constructing R names without allocating.
        let key = if key.get_tag().is_some_and(|tag| handlers.contains_key(tag)) {
            let value = PreservedSexp::new(yaml_to_robj(&mut key, simplify, handlers)?);
            let name = name_if_bare_string(&value.value())?;
            PreparedKey::Handled { name, value }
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
    tag: &Tag,
    node: &mut Yaml,
    simplify: bool,
    handlers: &HandlerRegistry,
) -> Fallible<Sexp> {
    let value = yaml_to_robj(node, simplify, handlers)?;
    if let Some(handler) = handlers.get(tag) {
        return r_ext::call1(handler, value);
    }

    let value_guard = PreservedSexp::new(value);
    let tag_value = PreservedSexp::new(tag_attribute(tag)?);
    let mut value = value_guard.value();
    r_ext::set_attrib_sym(&mut value, r_ext::sym_yaml_tag(), tag_value.value())?;
    Ok(value)
}

fn tag_attribute(tag: &Tag) -> Fallible<Sexp> {
    // The writer accepts YAML syntax in yaml_tag. Keep the resolved name
    // unless it needs escaping or would be read as a different tag.
    let name = tag.suffix.as_str();
    let shorthand = name
        .strip_prefix('!')
        .or_else(|| name.strip_prefix(YAML_PREFIX));
    let suffix = shorthand.unwrap_or(name);
    if !suffix.is_empty()
        && suffix.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || b"-#;/?:@&=+$_.~*'()".contains(&b)
                || (shorthand.is_none() && b"!,[]".contains(&b))
        })
    {
        return r_ext::string_scalar(name);
    }

    // Let Saphyr spell the tag verbatim on an empty scalar, e.g. !<!!null>.
    let empty = Yaml::Representation("".into(), ScalarStyle::Plain, Some(Cow::Borrowed(tag)));
    let mut yaml = String::new();
    saphyr::YamlEmitter::new(&mut yaml)
        .dump(&empty)
        .map_err(|err| api_other(err.to_string()))?;
    r_ext::string_scalar(crate::yaml_body(&yaml, false).trim_end())
}

fn wrap_unsupported(err: savvy::Error) -> savvy::Error {
    match err {
        savvy::Error::Aborted(token) => savvy::Error::Aborted(token),
        other => api_other(format!("Unsupported YAML: {other}")),
    }
}

// A %TAG directive can split the URI anywhere. Only give Saphyr the core
// handle for built-in tags. R handlers need the full name for all others.
pub(crate) fn normalize_tag(tag: &mut Option<Cow<Tag>>, kind: &str) -> Fallible<()> {
    let Some(t) = tag else { return Ok(()) };
    let t = t.to_mut();
    t.suffix.insert_str(0, &t.handle);
    t.handle.clear();
    if t.suffix == "!" {
        // A non-specific ! requests the default string, sequence or mapping type.
        *tag = None;
    } else if let Some(name) = t.suffix.strip_prefix(YAML_PREFIX) {
        if crate::check_core_tag(name, kind)? {
            t.handle.push_str(YAML_PREFIX);
            t.suffix.drain(..YAML_PREFIX.len());
        }
    }
    Ok(())
}

// Let an integer handler see every digit, even beyond Saphyr's i64 range.
fn is_integer(s: &str) -> bool {
    let (digits, radix) = if let Some(hex) = s.strip_prefix("0x") {
        (hex, 16)
    } else if let Some(octal) = s.strip_prefix("0o") {
        (octal, 8)
    } else {
        (s.strip_prefix(['+', '-']).unwrap_or(s), 10)
    };
    !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix))
}

fn implicit_scalar_kind(s: &str, style: ScalarStyle, wide_ints: bool) -> &'static str {
    if wide_ints && style == ScalarStyle::Plain && is_integer(s) {
        return "int";
    }
    let scalar = Scalar::parse_from_cow_and_metadata(Cow::Borrowed(s), style, None)
        .expect("untagged scalars always resolve");
    match scalar {
        Scalar::String(_) => "str",
        Scalar::Null => "null",
        Scalar::Boolean(_) => "bool",
        Scalar::FloatingPoint(_) => "float",
        Scalar::Integer(_) => "int",
    }
}

pub(crate) fn load_yaml_documents<'a>(
    parser: Parser<'a, impl Input>,
    multi: bool,
    handlers: &'a HandlerRegistry,
) -> Fallible<Vec<Yaml<'a>>> {
    let tags: Vec<_> = handlers
        .keys()
        .filter(|t| t.is_yaml_core_schema())
        .collect();
    let wide_ints = tags.iter().any(|t| t.suffix == "int");
    let mut loader = YamlLoader::default();
    for item in parser {
        let (mut event, span) =
            item.map_err(|err| api_other(format!("YAML parse error: {err}")))?;
        let mut keep_text = false;
        match &mut event {
            Event::Scalar(value, style, _, tag) if tag.is_some() || !tags.is_empty() => {
                if tag.is_some() {
                    normalize_tag(tag, "scalar")?;
                    // Preserve text for bare ! and custom tags.
                    *style = ScalarStyle::SingleQuoted;
                }
                let kind = match tag.as_deref() {
                    Some(t) if t.is_yaml_core_schema() => Some(t.suffix.as_str()),
                    Some(_) => None,
                    None => Some(implicit_scalar_kind(value, *style, wide_ints)),
                };
                if let Some(&t) = kind.and_then(|k| tags.iter().find(|t| t.suffix == k)) {
                    // Saphyr compares representations by text, style and tag.
                    // Give 16 and !!int "16" the same style and tag.
                    *tag = Some(Cow::Borrowed(t));
                    *style = ScalarStyle::Plain;
                    keep_text = true;
                } else if let Some(core) = tag.as_ref().filter(|t| t.is_yaml_core_schema()) {
                    // Explicit tags take precedence over quoting (e.g. !!int "1").
                    *style = ScalarStyle::Plain;
                    // Invalid scalars become BadValue, which would compare equal.
                    if Scalar::parse_from_cow_and_metadata(Cow::Borrowed(value), *style, Some(core))
                        .is_none()
                    {
                        return Err(api_other(
                            "Unsupported YAML: Encountered an invalid YAML scalar value",
                        ));
                    }
                }
            }
            Event::SequenceStart(_, tag @ Some(_)) => normalize_tag(tag, "sequence")?,
            Event::MappingStart(_, tag @ Some(_)) => normalize_tag(tag, "mapping")?,
            _ => {}
        }
        let done = !multi && matches!(event, Event::DocumentEnd);
        loader.early_parse(!keep_text);
        loader.on_event(event, span);
        if let Some(err) = loader.error() {
            return Err(api_other(format!("YAML parse error: {err}")));
        }
        if done {
            break;
        }
    }
    Ok(loader.into_documents())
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
            let docs = load_yaml_documents(Parser::new_from_str(first), multi, handlers)?;
            docs_to_robj(docs, multi, simplify, handlers)
        }
        _ => {
            let joined_iter = joined_lines_iter(&text)?;
            let docs = load_yaml_documents(Parser::new_from_iter(joined_iter), multi, handlers)?;
            docs_to_robj(docs, multi, simplify, handlers)
        }
    }
}

fn docs_to_robj(
    mut docs: Vec<Yaml<'_>>,
    multi: bool,
    simplify: bool,
    handlers: &HandlerRegistry,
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

pub(crate) fn joined_lines_iter(text: &StringSexp) -> Fallible<impl Iterator<Item = char>> {
    let mut lines = Vec::with_capacity(text.len());
    for i in 0..text.len() {
        let line = r_ext::string_elt(text, i)?;
        if line.is_na() {
            return Err(api_other("`text` must not contain NA strings"));
        }
        lines.push(line);
    }
    Ok(lines
        .into_iter()
        .enumerate()
        .flat_map(|(i, line)| (i != 0).then_some('\n').into_iter().chain(line.chars())))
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
    let docs = load_yaml_documents(Parser::new_from_str(&contents), multi, handlers)?;
    docs_to_robj(docs, multi, simplify, handlers)
}
