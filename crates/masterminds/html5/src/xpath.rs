//! PHP's DOMXPath over the arena DOM: XPath 1.0 location paths (child, descendant(-or-self), attribute,
//! self, parent, ancestor(-or-self), following-/preceding-sibling axes; name, `*`, text(), node(),
//! comment() tests; predicates), unions, comparisons, arithmetic, and/or, and the functions last,
//! position, count, contains, starts-with, string, string-length, normalize-space, concat, translate, name,
//! local-name, namespace-uri, not, boolean, true, false, number. Unsupported syntax gives None (PHP's
//! query() returning false with a warning).

use super::dom::{Dom, NodeData, NodeId, DOCUMENT};

/// DOMXPath::query($expression, $contextNode): the node set, None for an invalid expression or one that
/// is not a node set
pub fn query(dom: &Dom, expression: &str, context: XNode) -> Option<Vec<XNode>> {
    match evaluate(dom, expression, context)? {
        Value::Nodes(n) => Some(n),
        _ => None,
    }
}

/// DOMXPath::evaluate($expression, $contextNode)
pub fn evaluate(dom: &Dom, expression: &str, context: XNode) -> Option<Value> {
    let expr = XPathParser::parse(expression)?;
    eval(dom, &expr, &Ctx { node: context, pos: 1, size: 1 })
}

/// the node of a DOM node id
pub fn node(dom: &Dom, id: NodeId) -> XNode {
    match &dom.nodes[id].data {
        NodeData::Document | NodeData::DocumentFragment => XNode::Root,
        NodeData::Element { .. } => XNode::Elem(id),
        _ => XNode::Text(id),
    }
}

/// Crawler::xpathLiteral(): the string as an XPath literal
pub fn xpath_literal(s: &str) -> String {
    if !s.contains('\'') {
        return format!("'{s}'");
    }
    if !s.contains('"') {
        return format!("\"{s}\"");
    }
    let mut string = s;
    let mut parts = vec![];
    loop {
        match string.find('\'') {
            Some(pos) => {
                parts.push(format!("'{}'", &string[..pos]));
                parts.push("\"'\"".to_string());
                string = &string[pos + 1..];
            }
            None => {
                parts.push(format!("'{string}'"));
                break;
            }
        }
    }
    format!("concat({})", parts.join(", "))
}

fn attrs(dom: &Dom, e: NodeId) -> &[(String, String)] {
    match &dom.nodes[e].data {
        NodeData::Element { attrs, .. } => attrs,
        _ => &[],
    }
}


/// A node of a result: the document, an element, an attribute (element, index), or a text, CDATA or
/// comment node
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XNode {
    /// The document node.
    Root,
    /// An element.
    Elem(NodeId),
    /// An attribute: the element and the index of the attribute.
    Attr(NodeId, usize),
    /// A text, CDATA, comment or processing instruction node.
    Text(NodeId),
}

impl XNode {
    fn order(&self) -> (usize, usize) {
        match *self {
            XNode::Root => (0, 0),
            XNode::Elem(n) | XNode::Text(n) => (n, 0),
            XNode::Attr(n, i) => (n, i + 1),
        }
    }
}

/// The value of an expression
#[derive(Clone, Debug)]
pub enum Value {
    /// A node-set.
    Nodes(Vec<XNode>),
    /// A string.
    Str(String),
    /// A number.
    Num(f64),
    /// A boolean.
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq)]
enum Axis {
    Child,
    Descendant,
    DescendantOrSelf,
    Attribute,
    SelfAxis,
    Parent,
    Ancestor,
    AncestorOrSelf,
    FollowingSibling,
    PrecedingSibling,
}


#[derive(Clone, Debug, PartialEq)]
enum Test {
    Name(String),
    Any,
    Text,
    Comment,
    Node,
}

#[derive(Clone, Debug)]
struct Step {
    axis: Axis,
    test: Test,
    predicates: Vec<Expr>,
}

#[derive(Clone, Debug)]
enum Expr {
    /// absolute (from the root) or relative to the context
    Path { absolute: bool, steps: Vec<Step> },
    /// a filter expression followed by steps
    Filter { primary: Box<Expr>, predicates: Vec<Expr>, steps: Vec<Step> },
    Str(String),
    Num(f64),
    Call(String, Vec<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Slash,
    DSlash,
    LBr,
    RBr,
    LPar,
    RPar,
    At,
    Comma,
    Pipe,
    Dot,
    DDot,
    Star,
    Name(String),
    Str(String),
    Num(f64),
    Op(String),
}

fn tokenize(s: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        match ch {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '/' if c.get(i + 1) == Some(&'/') => {
                out.push(Tok::DSlash);
                i += 2;
            }
            '/' => {
                out.push(Tok::Slash);
                i += 1;
            }
            '[' | ']' | '(' | ')' | '@' | ',' | '|' => {
                out.push(match ch {
                    '[' => Tok::LBr,
                    ']' => Tok::RBr,
                    '(' => Tok::LPar,
                    ')' => Tok::RPar,
                    '@' => Tok::At,
                    ',' => Tok::Comma,
                    _ => Tok::Pipe,
                });
                i += 1;
            }
            '.' if c.get(i + 1) == Some(&'.') => {
                out.push(Tok::DDot);
                i += 2;
            }
            '.' if !c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) => {
                out.push(Tok::Dot);
                i += 1;
            }
            '*' => {
                // a multiply operator after an operand
                let operand = matches!(out.last(), Some(Tok::Name(_) | Tok::Str(_) | Tok::Num(_) | Tok::RPar | Tok::RBr | Tok::Dot | Tok::DDot | Tok::Star));
                out.push(if operand && !matches!(out.last(), Some(Tok::At)) { Tok::Op("*".into()) } else { Tok::Star });
                i += 1;
            }
            '"' | '\'' => {
                let end = c[i + 1..].iter().position(|&x| x == ch)? + i + 1;
                out.push(Tok::Str(c[i + 1..end].iter().collect()));
                i = end + 1;
            }
            '=' | '+' | '-' => {
                out.push(Tok::Op(ch.to_string()));
                i += 1;
            }
            '!' | '<' | '>' => {
                if c.get(i + 1) == Some(&'=') {
                    out.push(Tok::Op(format!("{ch}=")));
                    i += 2;
                } else if ch == '!' {
                    return None;
                } else {
                    out.push(Tok::Op(ch.to_string()));
                    i += 1;
                }
            }
            d if d.is_ascii_digit() || d == '.' => {
                let start = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                out.push(Tok::Num(c[start..i].iter().collect::<String>().parse().ok()?));
            }
            a if a.is_alphabetic() || a == '_' => {
                let start = i;
                while i < c.len() && (c[i].is_alphanumeric() || matches!(c[i], '_' | '-' | '.' | ':')) {
                    // an axis separator
                    if c[i] == ':' && c.get(i + 1) == Some(&':') {
                        break;
                    }
                    i += 1;
                }
                let name: String = c[start..i].iter().collect();
                let operand = matches!(out.last(), Some(Tok::Name(_) | Tok::Str(_) | Tok::Num(_) | Tok::RPar | Tok::RBr | Tok::Dot | Tok::DDot | Tok::Star));
                if operand && matches!(name.as_str(), "and" | "or" | "div" | "mod") {
                    out.push(Tok::Op(name));
                } else {
                    out.push(Tok::Name(name));
                }
                if c.get(i) == Some(&':') && c.get(i + 1) == Some(&':') {
                    out.push(Tok::Op("::".into()));
                    i += 2;
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

struct XPathParser {
    toks: Vec<Tok>,
    pos: usize,
}

impl XPathParser {
    fn parse(s: &str) -> Option<Expr> {
        let mut p = XPathParser { toks: tokenize(s)?, pos: 0 };
        let e = p.expr()?;
        (p.pos == p.toks.len()).then_some(e)
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn op(&mut self, ops: &[&str]) -> Option<String> {
        if let Some(Tok::Op(o)) = self.peek() {
            if ops.contains(&o.as_str()) {
                let o = o.clone();
                self.pos += 1;
                return Some(o);
            }
        }
        None
    }

    fn expr(&mut self) -> Option<Expr> {
        self.binary(0)
    }

    fn binary(&mut self, level: usize) -> Option<Expr> {
        const LEVELS: [&[&str]; 5] = [&["or"], &["and"], &["=", "!="], &["<", ">", "<=", ">="], &["+", "-"]];
        if level == LEVELS.len() {
            return self.multiplicative();
        }
        let mut left = self.binary(level + 1)?;
        while let Some(o) = self.op(LEVELS[level]) {
            let right = self.binary(level + 1)?;
            left = Expr::Binary(o, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn multiplicative(&mut self) -> Option<Expr> {
        let mut left = self.unary()?;
        while let Some(o) = self.op(&["*", "div", "mod"]) {
            let right = self.unary()?;
            left = Expr::Binary(o, Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn unary(&mut self) -> Option<Expr> {
        if self.op(&["-"]).is_some() {
            return Some(Expr::Neg(Box::new(self.unary()?)));
        }
        let mut left = self.path()?;
        while self.eat(&Tok::Pipe) {
            let right = self.path()?;
            left = Expr::Binary("|".into(), Box::new(left), Box::new(right));
        }
        Some(left)
    }

    fn path(&mut self) -> Option<Expr> {
        match self.peek()? {
            Tok::Slash => {
                self.pos += 1;
                let steps = if self.starts_step() { self.relative()? } else { vec![] };
                Some(Expr::Path { absolute: true, steps })
            }
            Tok::DSlash => {
                self.pos += 1;
                let mut steps = vec![Step { axis: Axis::DescendantOrSelf, test: Test::Node, predicates: vec![] }];
                steps.extend(self.relative()?);
                Some(Expr::Path { absolute: true, steps })
            }
            Tok::Str(_) | Tok::Num(_) | Tok::LPar => self.filter(),
            Tok::Name(n) if self.toks.get(self.pos + 1) == Some(&Tok::LPar) && !matches!(n.as_str(), "text" | "node" | "comment") => self.filter(),
            _ => Some(Expr::Path { absolute: false, steps: self.relative()? }),
        }
    }

    fn filter(&mut self) -> Option<Expr> {
        let primary = match self.peek()?.clone() {
            Tok::Str(s) => {
                self.pos += 1;
                Expr::Str(s)
            }
            Tok::Num(n) => {
                self.pos += 1;
                Expr::Num(n)
            }
            Tok::LPar => {
                self.pos += 1;
                let e = self.expr()?;
                self.eat(&Tok::RPar).then_some(())?;
                e
            }
            Tok::Name(n) => {
                self.pos += 2;
                let mut args = vec![];
                if !self.eat(&Tok::RPar) {
                    loop {
                        args.push(self.expr()?);
                        if self.eat(&Tok::RPar) {
                            break;
                        }
                        self.eat(&Tok::Comma).then_some(())?;
                    }
                }
                Expr::Call(n, args)
            }
            _ => return None,
        };
        let predicates = self.predicates()?;
        let steps = match self.peek() {
            Some(Tok::Slash) => {
                self.pos += 1;
                self.relative()?
            }
            Some(Tok::DSlash) => {
                self.pos += 1;
                let mut s = vec![Step { axis: Axis::DescendantOrSelf, test: Test::Node, predicates: vec![] }];
                s.extend(self.relative()?);
                s
            }
            _ => vec![],
        };
        if predicates.is_empty() && steps.is_empty() {
            return Some(primary);
        }
        Some(Expr::Filter { primary: Box::new(primary), predicates, steps })
    }

    fn starts_step(&self) -> bool {
        matches!(self.peek(), Some(Tok::Name(_) | Tok::Star | Tok::At | Tok::Dot | Tok::DDot))
    }

    fn relative(&mut self) -> Option<Vec<Step>> {
        let mut steps = vec![self.step()?];
        loop {
            if self.eat(&Tok::Slash) {
                steps.push(self.step()?);
            } else if self.eat(&Tok::DSlash) {
                steps.push(Step { axis: Axis::DescendantOrSelf, test: Test::Node, predicates: vec![] });
                steps.push(self.step()?);
            } else {
                return Some(steps);
            }
        }
    }

    fn predicates(&mut self) -> Option<Vec<Expr>> {
        let mut out = vec![];
        while self.eat(&Tok::LBr) {
            out.push(self.expr()?);
            self.eat(&Tok::RBr).then_some(())?;
        }
        Some(out)
    }

    fn step(&mut self) -> Option<Step> {
        if self.eat(&Tok::Dot) {
            return Some(Step { axis: Axis::SelfAxis, test: Test::Node, predicates: vec![] });
        }
        if self.eat(&Tok::DDot) {
            return Some(Step { axis: Axis::Parent, test: Test::Node, predicates: vec![] });
        }
        let mut axis = Axis::Child;
        if self.eat(&Tok::At) {
            axis = Axis::Attribute;
        } else if let (Some(Tok::Name(a)), Some(Tok::Op(o))) = (self.toks.get(self.pos).cloned(), self.toks.get(self.pos + 1)) {
            if o == "::" {
                axis = match a.as_str() {
                    "child" => Axis::Child,
                    "descendant" => Axis::Descendant,
                    "descendant-or-self" => Axis::DescendantOrSelf,
                    "attribute" => Axis::Attribute,
                    "self" => Axis::SelfAxis,
                    "parent" => Axis::Parent,
                    "ancestor" => Axis::Ancestor,
                    "ancestor-or-self" => Axis::AncestorOrSelf,
                    "following-sibling" => Axis::FollowingSibling,
                    "preceding-sibling" => Axis::PrecedingSibling,
                    _ => return None,
                };
                self.pos += 2;
            }
        }
        let test = match self.peek()?.clone() {
            Tok::Star => {
                self.pos += 1;
                Test::Any
            }
            Tok::Name(n) if matches!(n.as_str(), "text" | "node" | "comment") && self.toks.get(self.pos + 1) == Some(&Tok::LPar) => {
                self.pos += 2;
                self.eat(&Tok::RPar).then_some(())?;
                match n.as_str() {
                    "text" => Test::Text,
                    "comment" => Test::Comment,
                    _ => Test::Node,
                }
            }
            Tok::Name(n) => {
                self.pos += 1;
                Test::Name(n)
            }
            _ => return None,
        };
        Some(Step { axis, test, predicates: self.predicates()? })
    }
}

struct Ctx {
    node: XNode,
    pos: usize,
    size: usize,
}

fn children(dom: &Dom, n: XNode) -> Vec<XNode> {
    let id = match n {
        XNode::Root => DOCUMENT,
        XNode::Elem(e) => e,
        _ => return vec![],
    };
    dom.nodes[id]
        .children
        .iter()
        .filter_map(|&c| match &dom.nodes[c].data {
            NodeData::Element { .. } => Some(XNode::Elem(c)),
            NodeData::Text(_) | NodeData::Cdata(_) | NodeData::Comment(_) | NodeData::Pi { .. } => Some(XNode::Text(c)),
            _ => None,
        })
        .collect()
}

fn is_text(dom: &Dom, n: XNode) -> bool {
    matches!(n, XNode::Text(t) if matches!(dom.nodes[t].data, NodeData::Text(_) | NodeData::Cdata(_)))
}

fn is_comment(dom: &Dom, n: XNode) -> bool {
    matches!(n, XNode::Text(t) if matches!(dom.nodes[t].data, NodeData::Comment(_)))
}

fn siblings(dom: &Dom, n: XNode) -> Vec<XNode> {
    match parent(dom, n) {
        Some(p) if !matches!(n, XNode::Attr(..)) => children(dom, p),
        _ => vec![],
    }
}

fn descendants(dom: &Dom, n: XNode, out: &mut Vec<XNode>) {
    for c in children(dom, n) {
        out.push(c);
        descendants(dom, c, out);
    }
}

fn parent(dom: &Dom, n: XNode) -> Option<XNode> {
    match n {
        XNode::Root => None,
        XNode::Attr(e, _) => Some(XNode::Elem(e)),
        XNode::Elem(e) | XNode::Text(e) => match dom.parent(e)? {
            DOCUMENT => Some(XNode::Root),
            p => Some(XNode::Elem(p)),
        },
    }
}

/// The string-value of a node.
pub fn string_value(dom: &Dom, n: XNode) -> String {
    match n {
        XNode::Attr(e, i) => attrs(dom, e).get(i).map(|(_, v)| v.clone()).unwrap_or_default(),
        XNode::Text(t) => match &dom.nodes[t].data {
            NodeData::Text(s) | NodeData::Cdata(s) | NodeData::Comment(s) => s.clone(),
            NodeData::Pi { data, .. } => data.clone(),
            _ => String::new(),
        },
        _ => {
            let mut all = vec![];
            descendants(dom, n, &mut all);
            all.into_iter().filter(|&d| is_text(dom, d)).map(|d| string_value(dom, d)).collect()
        }
    }
}

/// The name of a node (name()).
pub fn name_of(dom: &Dom, n: XNode) -> String {
    match n {
        XNode::Elem(e) => dom.tag_name(e).unwrap_or("").to_string(),
        XNode::Attr(e, i) => attrs(dom, e).get(i).map(|(k, _)| k.clone()).unwrap_or_default(),
        _ => String::new(),
    }
}

fn matches_test(dom: &Dom, n: XNode, test: &Test, axis: &Axis) -> bool {
    match test {
        Test::Node => !matches!(n, XNode::Attr(..)) || *axis == Axis::Attribute || *axis == Axis::SelfAxis,
        Test::Text => is_text(dom, n),
        Test::Comment => is_comment(dom, n),
        Test::Any => match axis {
            Axis::Attribute => matches!(n, XNode::Attr(..)),
            _ => matches!(n, XNode::Elem(_)),
        },
        Test::Name(name) => match (axis, n) {
            (Axis::Attribute, XNode::Attr(..)) | (_, XNode::Elem(_)) => name_of(dom, n) == *name,
            _ => false,
        },
    }
}

fn sort_nodes(nodes: &mut Vec<XNode>) {
    nodes.sort_by_key(|n| n.order());
    nodes.dedup();
}

fn apply_step(dom: &Dom, input: &[XNode], step: &Step) -> Option<Vec<XNode>> {
    let mut out = vec![];
    for &n in input {
        let candidates: Vec<XNode> = match step.axis {
            Axis::Child => children(dom, n),
            Axis::Descendant => {
                let mut d = vec![];
                descendants(dom, n, &mut d);
                d
            }
            Axis::DescendantOrSelf => {
                let mut d = vec![n];
                descendants(dom, n, &mut d);
                d
            }
            Axis::Attribute => match n {
                XNode::Elem(e) => (0..attrs(dom, e).len()).map(|i| XNode::Attr(e, i)).collect(),
                _ => vec![],
            },
            Axis::SelfAxis => vec![n],
            Axis::Parent => parent(dom, n).into_iter().collect(),
            // reverse axes: nearest first, for the positions of the predicates
            Axis::Ancestor | Axis::AncestorOrSelf => {
                let mut a = if step.axis == Axis::AncestorOrSelf { vec![n] } else { vec![] };
                let mut cur = n;
                while let Some(p) = parent(dom, cur) {
                    a.push(p);
                    cur = p;
                }
                a
            }
            Axis::FollowingSibling => {
                let sib = siblings(dom, n);
                sib.iter().position(|&x| x == n).map(|i| sib[i + 1..].to_vec()).unwrap_or_default()
            }
            Axis::PrecedingSibling => {
                let sib = siblings(dom, n);
                sib.iter().position(|&x| x == n).map(|i| sib[..i].iter().rev().copied().collect()).unwrap_or_default()
            }
        };

        let mut selected: Vec<XNode> = candidates.into_iter().filter(|&c| matches_test(dom, c, &step.test, &step.axis)).collect();
        for p in &step.predicates {
            selected = filter_predicate(dom, selected, p)?;
        }
        out.extend(selected);
    }
    sort_nodes(&mut out);
    Some(out)
}

fn filter_predicate(dom: &Dom, nodes: Vec<XNode>, p: &Expr) -> Option<Vec<XNode>> {
    let size = nodes.len();
    let mut out = vec![];
    for (i, n) in nodes.into_iter().enumerate() {
        let ctx = Ctx { node: n, pos: i + 1, size };
        let keep = match eval(dom, p, &ctx)? {
            Value::Num(x) => x == (i + 1) as f64,
            v => boolean(&v),
        };
        if keep {
            out.push(n);
        }
    }
    Some(out)
}

fn boolean(v: &Value) -> bool {
    match v {
        Value::Nodes(n) => !n.is_empty(),
        Value::Str(s) => !s.is_empty(),
        Value::Num(x) => *x != 0.0 && !x.is_nan(),
        Value::Bool(b) => *b,
    }
}

fn str_to_num(s: &str) -> f64 {
    let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-') {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

fn num_to_str(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else if x == x.trunc() {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn string(dom: &Dom, v: &Value) -> String {
    match v {
        Value::Nodes(n) => n.first().map(|&f| string_value(dom, f)).unwrap_or_default(),
        Value::Str(s) => s.clone(),
        Value::Num(x) => num_to_str(*x),
        Value::Bool(b) => b.to_string(),
    }
}

fn number(dom: &Dom, v: &Value) -> f64 {
    match v {
        Value::Num(x) => *x,
        Value::Bool(b) => *b as i32 as f64,
        v => str_to_num(&string(dom, v)),
    }
}

fn compare_atoms(op: &str, a: &Value, b: &Value, dom: &Dom) -> bool {
    if matches!(op, "=" | "!=") {
        let eq = if matches!(a, Value::Bool(_)) || matches!(b, Value::Bool(_)) {
            boolean(a) == boolean(b)
        } else if matches!(a, Value::Num(_)) || matches!(b, Value::Num(_)) {
            number(dom, a) == number(dom, b)
        } else {
            string(dom, a) == string(dom, b)
        };
        return if op == "=" { eq } else { !eq };
    }
    let (x, y) = (number(dom, a), number(dom, b));
    match op {
        "<" => x < y,
        ">" => x > y,
        "<=" => x <= y,
        _ => x >= y,
    }
}

fn compare(dom: &Dom, op: &str, a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Nodes(x), Value::Nodes(y)) => {
            x.iter().any(|&m| y.iter().any(|&n| compare_atoms(op, &Value::Str(string_value(dom, m)), &Value::Str(string_value(dom, n)), dom)))
        }
        (Value::Nodes(x), Value::Bool(_)) => compare_atoms(op, &Value::Bool(!x.is_empty()), b, dom),
        (Value::Bool(_), Value::Nodes(y)) => compare_atoms(op, a, &Value::Bool(!y.is_empty()), dom),
        (Value::Nodes(x), other) => x.iter().any(|&m| {
            let s = Value::Str(string_value(dom, m));
            let atom = if matches!(other, Value::Num(_)) { Value::Num(number(dom, &s)) } else { s };
            compare_atoms(op, &atom, other, dom)
        }),
        (other, Value::Nodes(y)) => y.iter().any(|&n| {
            let s = Value::Str(string_value(dom, n));
            let atom = if matches!(other, Value::Num(_)) { Value::Num(number(dom, &s)) } else { s };
            compare_atoms(op, other, &atom, dom)
        }),
        _ => compare_atoms(op, a, b, dom),
    }
}

fn eval(dom: &Dom, e: &Expr, ctx: &Ctx) -> Option<Value> {
    Some(match e {
        Expr::Str(s) => Value::Str(s.clone()),
        Expr::Num(n) => Value::Num(*n),
        Expr::Neg(x) => Value::Num(-number(dom, &eval(dom, x, ctx)?)),
        Expr::Path { absolute, steps } => {
            let mut nodes = vec![if *absolute { XNode::Root } else { ctx.node }];
            for s in steps {
                nodes = apply_step(dom, &nodes, s)?;
            }
            Value::Nodes(nodes)
        }
        Expr::Filter { primary, predicates, steps } => {
            let Value::Nodes(mut nodes) = eval(dom, primary, ctx)? else { return None };
            for p in predicates {
                nodes = filter_predicate(dom, nodes, p)?;
            }
            for s in steps {
                nodes = apply_step(dom, &nodes, s)?;
            }
            Value::Nodes(nodes)
        }
        Expr::Binary(op, a, b) => {
            let a = eval(dom, a, ctx)?;
            match op.as_str() {
                "or" => Value::Bool(boolean(&a) || boolean(&eval(dom, b, ctx)?)),
                "and" => Value::Bool(boolean(&a) && boolean(&eval(dom, b, ctx)?)),
                "|" => {
                    let (Value::Nodes(mut x), Value::Nodes(y)) = (a, eval(dom, b, ctx)?) else { return None };
                    x.extend(y);
                    sort_nodes(&mut x);
                    Value::Nodes(x)
                }
                "=" | "!=" | "<" | ">" | "<=" | ">=" => Value::Bool(compare(dom, op, &a, &eval(dom, b, ctx)?)),
                _ => {
                    let (x, y) = (number(dom, &a), number(dom, &eval(dom, b, ctx)?));
                    Value::Num(match op.as_str() {
                        "+" => x + y,
                        "-" => x - y,
                        "*" => x * y,
                        "div" => x / y,
                        _ => x % y,
                    })
                }
            }
        }
        Expr::Call(name, args) => {
            let arg = |i: usize| -> Option<Value> { eval(dom, args.get(i)?, ctx) };
            let str_arg = |i: usize| -> Option<String> {
                match args.get(i) {
                    Some(_) => Some(string(dom, &arg(i)?)),
                    None => Some(string_value(dom, ctx.node)),
                }
            };
            match (name.as_str(), args.len()) {
                ("last", 0) => Value::Num(ctx.size as f64),
                ("position", 0) => Value::Num(ctx.pos as f64),
                ("count", 1) => match arg(0)? {
                    Value::Nodes(n) => Value::Num(n.len() as f64),
                    _ => return None,
                },
                ("contains", 2) => Value::Bool(str_arg(0)?.contains(&str_arg(1)?)),
                ("starts-with", 2) => Value::Bool(str_arg(0)?.starts_with(&str_arg(1)?)),
                ("string", 0 | 1) => Value::Str(str_arg(0)?),
                ("string-length", 0 | 1) => Value::Num(str_arg(0)?.chars().count() as f64),
                ("normalize-space", 0 | 1) => Value::Str(str_arg(0)?.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")),
                // translate($s, $from, $to): every character of $from replaced with the one at the same
                // position of $to, or removed when $to is shorter (the first occurrence in $from wins)
                ("translate", 3) => {
                    let (from, to): (Vec<char>, Vec<char>) = (str_arg(1)?.chars().collect(), str_arg(2)?.chars().collect());
                    Value::Str(
                        str_arg(0)?
                            .chars()
                            .filter_map(|c| match from.iter().position(|&f| f == c) {
                                Some(i) => to.get(i).copied(),
                                None => Some(c),
                            })
                            .collect(),
                    )
                }
                ("concat", n) if n >= 2 => Value::Str((0..n).map(str_arg).collect::<Option<Vec<_>>>()?.concat()),
                ("name" | "local-name", 0) => Value::Str(name_of(dom, ctx.node)),
                ("name" | "local-name", 1) => match arg(0)? {
                    Value::Nodes(n) => Value::Str(n.first().map(|&f| name_of(dom, f)).unwrap_or_default()),
                    _ => return None,
                },
                ("namespace-uri", 0) => Value::Str(match ctx.node {
                    XNode::Elem(e) => dom.namespace_uri(e).unwrap_or("").to_string(),
                    _ => String::new(),
                }),
                ("namespace-uri", 1) => match arg(0)? {
                    Value::Nodes(n) => Value::Str(match n.first() {
                        Some(XNode::Elem(e)) => dom.namespace_uri(*e).unwrap_or("").to_string(),
                        _ => String::new(),
                    }),
                    _ => return None,
                },
                ("not", 1) => Value::Bool(!boolean(&arg(0)?)),
                ("boolean", 1) => Value::Bool(boolean(&arg(0)?)),
                ("true", 0) => Value::Bool(true),
                ("false", 0) => Value::Bool(false),
                ("number", 0) => Value::Num(str_to_num(&string_value(dom, ctx.node))),
                ("number", 1) => Value::Num(number(dom, &arg(0)?)),
                _ => return None,
            }
        }
    })
}

