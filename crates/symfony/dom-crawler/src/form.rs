//! `Symfony\Component\DomCrawler\Form` – a form of a page (from the form node or one of its submit
//! buttons): its fields, the values it submits and the URI and method it submits them to

use html5::dom::{Dom, NodeId};
use html5::xpath::{self, XNode};

use super::abstract_uri_element::{check_base, get_uri};
use super::field::{FieldValue, FormField, Kind, SetValue};
use super::form_field_registry::{Entry, FormFieldRegistry};

/// `Symfony\Component\DomCrawler\Form`: a form of a page and its fields.
pub struct Form<'a> {
    dom: &'a Dom,
    /// the form node
    node: NodeId,
    /// the node the form was created from (the form, or a button)
    button: NodeId,
    method: Option<String>,
    current_uri: Option<String>,
    fields: FormFieldRegistry,
}

/// urlencode()
pub fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// urldecode()
fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && s.is_char_boundary(i + 3) && u8::from_str_radix(&s[i + 1..i + 3], 16).is_ok() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// the top-level key parse_str() gives a variable name: up to the first `[`, spaces and dots made `_`
fn top_key(name: &str) -> String {
    let top = match name.find('[') {
        Some(i) if name[i..].contains(']') => &name[..i],
        _ => name,
    };
    top.trim_start_matches(' ').replace([' ', '.'], "_")
}

impl<'a> Form<'a> {
    /// new Form($node, $currentUri, $method, $baseHref)
    pub fn new(dom: &'a Dom, node: NodeId, current_uri: Option<&str>, method: Option<&str>, base_href: Option<&str>) -> Result<Form<'a>, String> {
        let (form_node, button) = Self::set_node(dom, node)?;
        let mut form = Form {
            dom,
            node: form_node,
            button,
            method: method.filter(|m| !m.is_empty()).map(str::to_uppercase),
            current_uri: current_uri.map(str::to_string),
            fields: FormFieldRegistry::new(),
        };
        check_base(&form.get_raw_uri(), current_uri)?;
        form.initialize(base_href)?;
        Ok(form)
    }

    /// getFormNode()
    pub fn get_form_node(&self) -> NodeId {
        self.node
    }

    /// setValues($values)
    pub fn set_values(&mut self, values: Vec<(String, SetValue)>) -> Result<&mut Self, String> {
        for (name, value) in values {
            self.fields.set(&name, value)?;
        }
        Ok(self)
    }

    /// getValues(): the values of the enabled fields that have one (no files)
    pub fn get_values(&self) -> Vec<(String, FieldValue)> {
        let mut values = vec![];
        for (name, field) in self.fields.all() {
            if field.is_disabled(self.dom) {
                continue;
            }
            if !matches!(field.kind, Kind::File) && field.has_value() {
                let v = match field.kind {
                    Kind::Choice(_) => field.get_submitted_value(),
                    _ => field.get_value().clone(),
                };
                values.push((name, v));
            }
        }
        values
    }

    /// getFiles(): the file fields of a POST, PUT, DELETE or PATCH form
    pub fn get_files(&self) -> Vec<(String, FieldValue)> {
        if !matches!(self.get_method().as_str(), "POST" | "PUT" | "DELETE" | "PATCH") {
            return vec![];
        }
        self.fields
            .all()
            .into_iter()
            .filter(|(_, f)| !f.is_disabled(self.dom) && matches!(f.kind, Kind::File))
            .map(|(n, f)| (n, f.get_value().clone()))
            .collect()
    }

    /// getPhpValues(): as the variable / value pairs whose parse_str() gives the array PHP returns (the
    /// nested array of http_build_query() + parse_str() of every value)
    pub fn get_php_values(&self) -> Vec<(String, String)> {
        Self::pairs(self.get_values())
    }

    /// getPhpFiles(), as variable / value pairs
    pub fn get_php_files(&self) -> Vec<(String, String)> {
        Self::pairs(self.get_files())
    }

    fn pairs(values: Vec<(String, FieldValue)>) -> Vec<(String, String)> {
        let mut out = vec![];
        for (name, value) in values {
            match value {
                FieldValue::Null => {}
                FieldValue::Str(v) => out.push((name, v)),
                FieldValue::List(l) => out.extend(l.into_iter().map(|(k, v)| (format!("{name}[{k}]"), v))),
            }
        }
        out
    }

    /// getUri(): a GET form adds its values to the query
    pub fn get_uri(&self) -> Result<String, String> {
        let uri = get_uri(&self.get_raw_uri(), self.current_uri.as_deref())?;
        if matches!(self.get_method().as_str(), "POST" | "PUT" | "DELETE" | "PATCH") {
            return Ok(uri);
        }
        // array_merge($currentParameters, $this->getValues()): the query's variables by their top-level name
        let mut params: Vec<(String, Vec<(String, String)>)> = vec![];
        let query = uri.split_once('?').map(|(_, q)| q.split('#').next().unwrap_or("")).unwrap_or("");
        for part in query.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            let (k, v) = (urldecode(k), urldecode(v));
            let top = top_key(&k);
            if top.is_empty() {
                continue;
            }
            let rest = k[k.find('[').filter(|_| k.contains(']')).unwrap_or(k.len())..].to_string();
            let key = format!("{top}{rest}");
            match params.iter_mut().find(|(t, _)| *t == top) {
                Some((_, l)) if !rest.is_empty() => l.push((key, v)),
                Some((_, l)) => *l = vec![(key, v)],
                None => params.push((top, vec![(key, v)])),
            }
        }
        for (name, value) in Self::pairs_grouped(self.get_values()) {
            match params.iter_mut().find(|(t, _)| *t == name) {
                Some((_, l)) => *l = value,
                None => params.push((name, value)),
            }
        }
        let query_string = params.into_iter().flat_map(|(_, l)| l).map(|(k, v)| format!("{}={}", urlencode(&k), urlencode(&v))).collect::<Vec<_>>().join("&");
        let base = uri.split('?').next().unwrap_or("");
        Ok(format!("{base}?{query_string}").trim_end_matches('?').to_string())
    }

    fn pairs_grouped(values: Vec<(String, FieldValue)>) -> Vec<(String, Vec<(String, String)>)> {
        values
            .into_iter()
            .map(|(name, value)| {
                let l = match value {
                    FieldValue::Null => vec![],
                    FieldValue::Str(v) => vec![(name.clone(), v)],
                    FieldValue::List(l) => l.into_iter().map(|(k, v)| (format!("{name}[{k}]"), v)).collect(),
                };
                (name, l)
            })
            .collect()
    }

    /// getRawUri(): the button's formaction, else the form's action
    fn get_raw_uri(&self) -> String {
        if self.button != self.node {
            if let Some(a) = self.dom.attr(self.button, "formaction").filter(|a| !a.is_empty()) {
                return a.to_string();
            }
        }
        self.dom.attr(self.node, "action").unwrap_or("").to_string()
    }

    /// getMethod(): the given one, the button's formmethod, the form's method, else GET
    pub fn get_method(&self) -> String {
        if let Some(m) = &self.method {
            return m.clone();
        }
        if self.button != self.node {
            if let Some(m) = self.dom.attr(self.button, "formmethod").filter(|m| !m.is_empty()) {
                return m.to_uppercase();
            }
        }
        match self.dom.attr(self.node, "method").filter(|m| !m.is_empty()) {
            Some(m) => m.to_uppercase(),
            None => "GET".into(),
        }
    }

    /// getName()
    pub fn get_name(&self) -> String {
        self.dom.attr(self.node, "name").unwrap_or("").to_string()
    }

    /// has($name)
    pub fn has(&self, name: &str) -> bool {
        self.fields.has(name)
    }

    /// remove($name)
    pub fn remove(&mut self, name: &str) {
        self.fields.remove(name);
    }

    /// get($name)
    pub fn get(&self, name: &str) -> Result<&Entry, String> {
        self.fields.get(name)
    }

    /// get($name) of a single field, to set its value
    pub fn get_field_mut(&mut self, name: &str) -> Result<&mut FormField, String> {
        match self.fields.get_mut(name)? {
            Entry::Field(f) => Ok(f),
            Entry::Map(_) => Err(format!("\"{name}\" is a compound field.")),
        }
    }

    /// set($field)
    pub fn set(&mut self, field: FormField) {
        self.fields.add(field);
    }

    /// all()
    pub fn all(&self) -> Vec<(String, &FormField)> {
        self.fields.all()
    }

    /// offsetSet($name, $value)
    pub fn set_value(&mut self, name: &str, value: SetValue) -> Result<(), String> {
        self.fields.set(name, value)
    }

    /// disableValidation()
    pub fn disable_validation(&mut self) -> &mut Self {
        for f in self.fields.fields_mut() {
            if matches!(f.kind, Kind::Choice(_)) {
                f.disable_validation();
            }
        }
        self
    }

    /// setNode($node): the form of a button, or the form itself
    fn set_node(dom: &Dom, node: NodeId) -> Result<(NodeId, NodeId), String> {
        let tag = dom.tag_name(node).unwrap_or("");
        let button = node;
        let is_button = tag == "button" || (tag == "input" && matches!(dom.attr(node, "type").unwrap_or("").to_lowercase().as_str(), "submit" | "button" | "image"));
        if is_button {
            if let Some(form_id) = dom.attr(node, "form") {
                let q = format!("//*[@id={}]", xpath::xpath_literal(form_id));
                return match xpath::query(dom, &q, XNode::Root).and_then(|r| r.into_iter().next()) {
                    Some(XNode::Elem(form)) => Ok((form, button)),
                    _ => Err(format!("The selected node has an invalid form attribute ({form_id}).")),
                };
            }
            // we loop until we find a form ancestor
            let mut n = node;
            loop {
                match dom.parent(n).filter(|&p| dom.is_element(p)) {
                    None => return Err("The selected node does not have a form ancestor.".into()),
                    Some(p) => {
                        n = p;
                        if dom.tag_name(p) == Some("form") {
                            return Ok((p, button));
                        }
                    }
                }
            }
        } else if tag != "form" {
            return Err(format!("Unable to submit on a \"{tag}\" tag."));
        }
        Ok((node, button))
    }

    /// initialize(): the button and the fields of the form
    fn initialize(&mut self, base_href: Option<&str>) -> Result<(), String> {
        let dom = self.dom;
        // add submitted button if it has a valid name
        if dom.tag_name(self.button) != Some("form") && dom.attr(self.button, "name").is_some_and(|n| !n.is_empty()) {
            let name = dom.attr(self.button, "name").unwrap_or("").to_string();
            if dom.tag_name(self.button) == Some("input") && dom.attr(self.button, "type").unwrap_or("").eq_ignore_ascii_case("image") {
                // add the coordinates of the clicked image
                self.set(FormField::input(dom, self.button, Some(&format!("{name}.x")), Some("0"))?);
                self.set(FormField::input(dom, self.button, Some(&format!("{name}.y")), Some("0"))?);
            } else {
                self.set(FormField::input(dom, self.button, None, None)?);
            }
        }
        // find form elements corresponding to the current form
        let field_nodes = if let Some(id) = dom.attr(self.node, "id") {
            // corresponding elements are either descendants or have a matching HTML5 form attribute
            let form_id = xpath::xpath_literal(id);
            let q = format!(
                "( descendant::input[@form={0}] | descendant::button[@form={0}] | descendant::textarea[@form={0}] | descendant::select[@form={0}] | //form[@id={0}]//input[not(@form)] | //form[@id={0}]//button[not(@form)] | //form[@id={0}]//textarea[not(@form)] | //form[@id={0}]//select[not(@form)] )[( not(ancestor::template) or ancestor::turbo-stream )]",
                form_id
            );
            xpath::query(dom, &q, XNode::Root)
        } else {
            // do the xpath query with $this->node as the context node, to only find descendant elements
            // however, descendant elements with form attribute are not part of this form
            xpath::query(
                dom,
                "( descendant::input[not(@form)] | descendant::button[not(@form)] | descendant::textarea[not(@form)] | descendant::select[not(@form)] )[( not(ancestor::template) or ancestor::turbo-stream )]",
                XNode::Elem(self.node),
            )
        };
        for node in field_nodes.unwrap_or_default() {
            if let XNode::Elem(n) = node {
                self.add_field(n)?;
            }
        }
        if let Some(base) = base_href {
            if !base.is_empty() && dom.attr(self.node, "action").is_some_and(|a| !a.is_empty()) {
                self.current_uri = Some(base.to_string());
            }
        }
        Ok(())
    }

    /// addField($node)
    fn add_field(&mut self, node: NodeId) -> Result<(), String> {
        let dom = self.dom;
        let Some(name) = dom.attr(node, "name").filter(|n| !n.is_empty()) else { return Ok(()) };
        let name = name.to_string();
        let tag = dom.tag_name(node).unwrap_or("");
        let r#type = dom.attr(node, "type").unwrap_or("").to_lowercase();
        if tag == "select" || (tag == "input" && r#type == "checkbox") {
            self.set(FormField::choice(dom, node)?);
        } else if tag == "input" && r#type == "radio" {
            // there may be other fields with the same name that are no choice
            // fields already registered (see https://github.com/symfony/symfony/issues/11689)
            let existing_choice = matches!(self.fields.get(&name), Ok(Entry::Field(f)) if matches!(f.kind, Kind::Choice(_)));
            if existing_choice {
                if let Entry::Field(f) = self.fields.get_mut(&name)? {
                    f.add_choice(dom, node)?;
                }
            } else {
                self.set(FormField::choice(dom, node)?);
            }
        } else if tag == "input" && r#type == "file" {
            self.set(FormField::file(dom, node)?);
        } else if tag == "input" && !matches!(r#type.as_str(), "submit" | "button" | "image" | "reset") {
            self.set(FormField::input(dom, node, None, None)?);
        } else if tag == "textarea" {
            self.set(FormField::textarea(dom, node)?);
        }
        Ok(())
    }
}
