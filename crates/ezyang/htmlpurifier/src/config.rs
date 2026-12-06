//! `HTMLPurifier_Config`: configuration object that triggers customizable behavior.
//!
//! Directives are read with [`Config::get`]; the definitions (HTML, CSS, URI) built from them are cached on
//! the configuration object as in PHP.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::config_schema::{ConfigSchema, Info};
use crate::css_definition::CSSDefinition;
use crate::definition::Definition;
use crate::html_definition::HTMLDefinition;
use crate::php::{self, Key, Level, PArray, Value};
use crate::property_list::PropertyList;
use crate::uri_definition::URIDefinition;
use crate::var_parser::{self, flexible::Flexible, VarParser};

/// HTML Purifier's version
pub const VERSION: &str = "4.19.1";

/// a definition slot: nothing yet, a raw definition being customized, or the set-up definition
#[derive(Clone)]
enum Slot<T> {
    Empty,
    Raw(Rc<RefCell<T>>),
    Ready(Rc<T>),
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Slot::Empty
    }
}

/// What `HTMLPurifier_Config::create()` accepts
#[derive(Clone)]
pub enum ConfigInput {
    /// null: the default configuration
    Default,
    /// an existing configuration object (returned as is)
    Config(Rc<Config>),
    /// an array of directives (`loadArray()`)
    Array(PArray<Value>),
    /// the path of an INI file (`loadIni()`)
    Ini(String),
}

/// Configuration object that triggers customizable behavior.
pub struct Config {
    /// HTML Purifier's version
    pub version: &'static str,
    /// Whether or not to automatically finalize the object if a read operation is done.
    pub auto_finalize: Cell<bool>,
    serials: RefCell<PArray<Value>>,
    serial: RefCell<Option<String>>,
    parser: Cell<bool>,
    /// Reference HTMLPurifier_ConfigSchema for value checking.
    pub def: Rc<ConfigSchema>,
    html: RefCell<Slot<HTMLDefinition>>,
    css: RefCell<Slot<CSSDefinition>>,
    uri: RefCell<Slot<URIDefinition>>,
    finalized: Cell<bool>,
    plist: Rc<PropertyList>,
    alias_mode: Cell<bool>,
    /// Set to false if you do not want line and file numbers in errors.
    pub chatty: Cell<bool>,
    lock: RefCell<Option<String>>,
}

impl Config {
    /// `new HTMLPurifier_Config($definition, $parent)`
    pub fn new(definition: Rc<ConfigSchema>, parent: Option<Rc<PropertyList>>) -> Config {
        let parent = parent.unwrap_or_else(|| definition.default_plist.clone());
        Config {
            version: VERSION,
            auto_finalize: Cell::new(true),
            serials: RefCell::new(PArray::new()),
            serial: RefCell::new(None),
            parser: Cell::new(true),
            def: definition,
            html: RefCell::new(Slot::Empty),
            css: RefCell::new(Slot::Empty),
            uri: RefCell::new(Slot::Empty),
            finalized: Cell::new(false),
            plist: Rc::new(PropertyList::new(Some(parent))),
            alias_mode: Cell::new(false),
            chatty: Cell::new(true),
            lock: RefCell::new(None),
        }
    }

    /// Convenience constructor that creates a config object based on a mixed var
    pub fn create(config: ConfigInput, schema: Option<Rc<ConfigSchema>>) -> Rc<Config> {
        if let ConfigInput::Config(c) = config {
            return c;
        }
        let ret = match schema {
            None => Config::create_default(),
            Some(s) => Config::new(s, None),
        };
        match config {
            ConfigInput::Ini(f) => ret.load_ini(&f),
            ConfigInput::Array(a) => ret.load_array(&a),
            _ => {}
        }
        Rc::new(ret)
    }

    /// Creates a new config object that inherits from a previous one.
    pub fn inherit(config: &Config) -> Config {
        Config::new(config.def.clone(), Some(config.plist.clone()))
    }

    /// Convenience constructor that creates a default configuration object.
    pub fn create_default() -> Config {
        Config::new(ConfigSchema::instance(None), None)
    }

    /// Retrieves a value from the configuration.
    pub fn get(&self, key: &str) -> Value {
        if !self.finalized.get() {
            self.auto_finalize();
        }
        let Some(info) = self.def.info.get(&Key::from_str(key)) else {
            self.trigger_error(&format!("Cannot retrieve value of undefined directive {}", php::htmlspecialchars(key, php::Quotes::Compat)), Level::UserWarning);
            return Value::Null;
        };
        if let Info::Alias(real) = info {
            self.trigger_error(&format!("Cannot get value from aliased directive, use real name {real}"), Level::UserError);
            return Value::Null;
        }
        if let Some(lock) = self.lock.borrow().as_ref() {
            let ns = key.split('.').next().unwrap_or("");
            if ns != lock {
                self.trigger_error(
                    &format!(
                        "Cannot get value of namespace {ns} when lock for {lock} is active, this probably indicates a Definition setup method is accessing directives that are not within its namespace"
                    ),
                    Level::UserError,
                );
                return Value::Null;
            }
        }
        self.plist.get(key)
    }
    /// `(bool)$config->get($key)`
    pub fn get_bool(&self, key: &str) -> bool {
        self.get(key).truthy()
    }
    /// a string directive (`''` for null)
    pub fn get_str(&self, key: &str) -> String {
        self.get(key).to_php_string()
    }
    /// a string directive that may be null
    pub fn get_opt_str(&self, key: &str) -> Option<String> {
        match self.get(key) {
            Value::Null => None,
            v => Some(v.to_php_string()),
        }
    }
    /// a lookup directive as a set of keys
    pub fn get_lookup(&self, key: &str) -> PArray<bool> {
        self.get(key).lookup()
    }

    /// Retrieves an array of directives to values from a given namespace
    pub fn get_batch(&self, namespace: &str) -> Option<PArray<Value>> {
        if !self.finalized.get() {
            self.auto_finalize();
        }
        let full = self.get_all();
        match full.get_s(namespace) {
            Some(Value::Arr(a)) => Some(a.clone()),
            _ => {
                self.trigger_error(
                    &format!("Cannot retrieve undefined namespace {}", php::htmlspecialchars(namespace, php::Quotes::Compat)),
                    Level::UserWarning,
                );
                None
            }
        }
    }

    /// Returns a SHA-1 signature of a segment of the configuration object that uniquely identifies that
    /// particular configuration
    pub fn get_batch_serial(&self, namespace: &str) -> String {
        let cached = self.serials.borrow().get_s(namespace).cloned();
        if let Some(v) = cached {
            if v.truthy() {
                return v.to_php_string();
            }
        }
        let mut batch = self.get_batch(namespace).unwrap_or_default();
        batch.remove_s("DefinitionRev");
        let s = sha1_hex(&serialize(&Value::Arr(batch)));
        self.serials.borrow_mut().set(namespace, Value::Str(s.clone()));
        s
    }

    /// Returns a SHA-1 signature for the entire configuration object that uniquely identifies that
    /// particular configuration
    pub fn get_serial(&self) -> String {
        if let Some(s) = self.serial.borrow().as_ref() {
            if !s.is_empty() {
                return s.clone();
            }
        }
        let s = sha1_hex(&serialize(&Value::Arr(self.get_all())));
        *self.serial.borrow_mut() = Some(s.clone());
        s
    }

    /// Retrieves all directives, organized by namespace
    pub fn get_all(&self) -> PArray<Value> {
        if !self.finalized.get() {
            self.auto_finalize();
        }
        let mut ret: PArray<Value> = PArray::new();
        for (name, value) in self.plist.squash(false).iter() {
            let name = name.as_string();
            let mut it = name.splitn(2, '.');
            let ns = it.next().unwrap_or("").to_string();
            let key = it.next().unwrap_or("").to_string();
            let nsk = Key::from_str(&ns);
            if !ret.has(&nsk) {
                ret.set(nsk.clone(), Value::Arr(PArray::new()));
            }
            if let Some(Value::Arr(a)) = ret.get_mut(&nsk) {
                a.set(Key::from_str(&key), value.clone());
            }
        }
        ret
    }

    /// Sets a value to configuration.
    pub fn set(&self, key: &str, value: Value) {
        let namespace = key.split('.').next().unwrap_or("").to_string();
        if !key.contains('.') {
            // the deprecated set($namespace, $directive, $value) form has no Rust equivalent
            self.trigger_error(&format!("Cannot set undefined directive {} to value", php::htmlspecialchars(key, php::Quotes::Compat)), Level::UserWarning);
            return;
        }
        if self.is_finalized(Some("Cannot set directive after finalization")) {
            return;
        }
        let Some(def) = self.def.info.get(&Key::from_str(key)).cloned() else {
            self.trigger_error(&format!("Cannot set undefined directive {} to value", php::htmlspecialchars(key, php::Quotes::Compat)), Level::UserWarning);
            return;
        };
        if let Info::Alias(real) = &def {
            if self.alias_mode.get() {
                self.trigger_error(&format!("Double-aliases not allowed, please fix ConfigSchema bug with{key}"), Level::UserError);
                return;
            }
            self.alias_mode.set(true);
            self.set(real, value);
            self.alias_mode.set(false);
            self.trigger_error(&format!("{key} is an alias, preferred directive name is {real}"), Level::UserNotice);
            return;
        }
        let (type_, allow_null) = match &def {
            Info::Type(t) if *t < 0 => (-*t, true),
            Info::Type(t) => (*t, false),
            Info::Full { type_, allow_null, .. } => (*type_, *allow_null),
            Info::Alias(_) => unreachable!(),
        };
        let parsed = php::catch(|| {
            if self.parser.get() {
                var_parser::parse(&Flexible, value, type_, allow_null)
            } else {
                // $this->parser is null after finalize(): calling parse() on null is a fatal Error
                php::throw("Error", "Call to a member function parse() on null")
            }
        });
        let mut value = match parsed {
            Ok(v) => v,
            Err(e) if e.class == crate::var_parser_exception::CLASS => {
                self.trigger_error(
                    &format!("Value for {key} is of invalid type, should be {}", VarParser::get_type_name(type_)),
                    Level::UserWarning,
                );
                return;
            }
            Err(e) => php::throw(e.class, e.message),
        };
        if let (Value::Str(s), Info::Full { aliases, allowed, .. }) = (&value, &def) {
            let mut s = s.clone();
            if let Some(real) = aliases.as_ref().and_then(|a| a.get_s(&s)) {
                s = real.clone();
            }
            if let Some(allowed) = allowed {
                if !allowed.isset(&s) {
                    self.trigger_error(&format!("Value not supported, valid values are: {}", listify(allowed)), Level::UserWarning);
                    return;
                }
            }
            value = Value::Str(s);
        }
        self.plist.set(key, value);
        match namespace.as_str() {
            "HTML" => *self.html.borrow_mut() = Slot::Empty,
            "CSS" => *self.css.borrow_mut() = Slot::Empty,
            "URI" => *self.uri.borrow_mut() = Slot::Empty,
            _ => {}
        }
        self.serials.borrow_mut().set(namespace.as_str(), Value::Bool(false));
    }

    /// Retrieves object reference to the HTML definition.
    pub fn get_html_definition(&self) -> Rc<HTMLDefinition> {
        self.get_definition::<HTMLDefinition>(&self.html, "HTML")
    }
    /// Retrieves object reference to the CSS definition
    pub fn get_css_definition(&self) -> Rc<CSSDefinition> {
        self.get_definition::<CSSDefinition>(&self.css, "CSS")
    }
    /// Retrieves object reference to the URI definition
    pub fn get_uri_definition(&self) -> Rc<URIDefinition> {
        self.get_definition::<URIDefinition>(&self.uri, "URI")
    }
    /// `getHTMLDefinition(true, $optimized)`: the raw definition to customize, or None when it is cached
    pub fn get_raw_html_definition(&self, optimized: bool) -> Option<Rc<RefCell<HTMLDefinition>>> {
        self.get_raw_definition::<HTMLDefinition>(&self.html, "HTML", optimized)
    }
    /// `getCSSDefinition(true, $optimized)`
    pub fn get_raw_css_definition(&self, optimized: bool) -> Option<Rc<RefCell<CSSDefinition>>> {
        self.get_raw_definition::<CSSDefinition>(&self.css, "CSS", optimized)
    }
    /// `getURIDefinition(true, $optimized)`
    pub fn get_raw_uri_definition(&self, optimized: bool) -> Option<Rc<RefCell<URIDefinition>>> {
        self.get_raw_definition::<URIDefinition>(&self.uri, "URI", optimized)
    }
    /// During URI definition setup PHP already holds the definition being set up, so filters that read
    /// `getDefinition('URI')` in prepare() see its member variables; this publishes that partial state.
    pub(crate) fn publish_partial_uri_definition(&self, d: URIDefinition) {
        *self.uri.borrow_mut() = Slot::Ready(Rc::new(d));
    }
    /// `maybeGetRawHTMLDefinition()`
    pub fn maybe_get_raw_html_definition(&self) -> Option<Rc<RefCell<HTMLDefinition>>> {
        self.get_raw_html_definition(true)
    }
    /// `maybeGetRawCSSDefinition()`
    pub fn maybe_get_raw_css_definition(&self) -> Option<Rc<RefCell<CSSDefinition>>> {
        self.get_raw_css_definition(true)
    }
    /// `maybeGetRawURIDefinition()`
    pub fn maybe_get_raw_uri_definition(&self) -> Option<Rc<RefCell<URIDefinition>>> {
        self.get_raw_uri_definition(true)
    }

    /// `getDefinition($type)` (not raw): the definition cache never has a stored definition here (the
    /// Serializer cache only speeds PHP up, the definition built is the same)
    fn get_definition<T: Definition>(&self, slot: &RefCell<Slot<T>>, type_: &str) -> Rc<T> {
        if !self.finalized.get() {
            self.auto_finalize();
        }
        let current = slot.borrow().clone();
        match current {
            Slot::Ready(d) => return d,
            Slot::Raw(raw) => {
                let mut def = Rc::try_unwrap(raw).map(|c| c.into_inner()).unwrap_or_else(|rc| rc.borrow().clone());
                def.setup(self);
                let d = Rc::new(def);
                *slot.borrow_mut() = Slot::Ready(d.clone());
                return d;
            }
            Slot::Empty => {}
        }
        let mut def = T::create();
        *self.lock.borrow_mut() = Some(type_.to_string());
        def.setup(self);
        *self.lock.borrow_mut() = None;
        let d = Rc::new(def);
        *slot.borrow_mut() = Slot::Ready(d.clone());
        d
    }

    fn get_raw_definition<T: Definition>(&self, slot: &RefCell<Slot<T>>, type_: &str, optimized: bool) -> Option<Rc<RefCell<T>>> {
        if !self.finalized.get() {
            self.auto_finalize();
        }
        if optimized && self.get(&format!("{type_}.DefinitionID")).is_null() {
            crate::exception::throw(format!("Cannot retrieve raw version without specifying %{type_}.DefinitionID"));
        }
        let current = slot.borrow().clone();
        match current {
            Slot::Ready(d) => {
                if !optimized {
                    let extra = if self.chatty.get() { " (try moving this code block earlier in your initialization)" } else { "" };
                    crate::exception::throw(format!("Cannot retrieve raw definition after it has already been setup{extra}"));
                }
                check_optimized(d.base().optimized, optimized, self.chatty.get());
                return None;
            }
            Slot::Raw(raw) => {
                let o = raw.borrow().base().optimized;
                check_optimized(o, optimized, self.chatty.get());
                return Some(raw);
            }
            Slot::Empty => {}
        }
        if !optimized && !self.get(&format!("{type_}.DefinitionID")).is_null() {
            if self.chatty.get() {
                self.trigger_error(
                    "Due to a documentation error in previous version of HTML Purifier, your definitions are not being cached.  If this is OK, you can remove the %$type.DefinitionRev and %$type.DefinitionID declaration.  Otherwise, modify your code to use maybeGetRawDefinition, and test if the returned value is null before making any edits (if it is null, that means that a cached version is available, and no raw operations are necessary).  See <a href=\"http://htmlpurifier.org/docs/enduser-customize.html#optimized\">Customize</a> for more details",
                    Level::UserWarning,
                );
            } else {
                self.trigger_error("Useless DefinitionID declaration", Level::UserWarning);
            }
        }
        let mut def = T::create();
        def.base_mut().optimized = Some(optimized);
        let raw = Rc::new(RefCell::new(def));
        *slot.borrow_mut() = Slot::Raw(raw.clone());
        Some(raw)
    }

    /// Loads configuration values from an array with the following structure: Namespace.Directive => Value
    pub fn load_array(&self, config_array: &PArray<Value>) {
        if self.is_finalized(Some("Cannot load directives after finalization")) {
            return;
        }
        for (key, value) in config_array.iter() {
            let key = key.as_string().replace('_', ".");
            if key.contains('.') {
                self.set(&key, value.clone());
            } else if let Value::Arr(ns_values) = value {
                for (directive, value2) in ns_values.iter() {
                    self.set(&format!("{key}.{directive}"), value2.clone());
                }
            }
        }
    }

    /// Returns a list of array(namespace, directive) for all directives that are allowed in a web-form
    /// context as per an allowed namespaces/directives list.
    pub fn get_allowed_directives_for_form(allowed: Option<&[&str]>, schema: Option<&ConfigSchema>) -> Vec<(String, String)> {
        let inst;
        let schema = match schema {
            Some(s) => s,
            None => {
                inst = ConfigSchema::instance(None);
                &inst
            }
        };
        let mut allowed_ns = PArray::new();
        let mut allowed_directives = PArray::new();
        let mut blacklisted = PArray::new();
        if let Some(allowed) = allowed {
            for nd in allowed {
                if nd.contains('.') {
                    if let Some(rest) = nd.strip_prefix('-') {
                        blacklisted.set(rest, true);
                    } else {
                        allowed_directives.set(*nd, true);
                    }
                } else {
                    allowed_ns.set(*nd, true);
                }
            }
        }
        let mut ret = Vec::new();
        for (key, def) in schema.info.iter() {
            let key = key.as_string();
            let mut it = key.splitn(2, '.');
            let ns = it.next().unwrap_or("").to_string();
            let directive = it.next().unwrap_or("").to_string();
            if allowed.is_some() {
                let full = format!("{ns}.{directive}");
                if blacklisted.isset(&full) {
                    continue;
                }
                if !allowed_directives.isset(&full) && !allowed_ns.isset(&ns) {
                    continue;
                }
            }
            if matches!(def, Info::Alias(_)) {
                continue;
            }
            if directive == "DefinitionID" || directive == "DefinitionRev" {
                continue;
            }
            ret.push((ns, directive));
        }
        ret
    }

    /// Prepares an array from a form into something usable for the more strict parts of HTMLPurifier_Config
    pub fn prepare_array_from_form(array: &PArray<Value>, index: Option<&str>, allowed: Option<&[&str]>, schema: Option<&ConfigSchema>) -> PArray<Value> {
        let array = match index {
            Some(i) => match array.get_s(i) {
                Some(Value::Arr(a)) => a.clone(),
                _ => PArray::new(),
            },
            None => array.clone(),
        };
        let mut ret: PArray<Value> = PArray::new();
        for (ns, directive) in Config::get_allowed_directives_for_form(allowed, schema) {
            let skey = format!("{ns}.{directive}");
            let set = |ret: &mut PArray<Value>, v: Value| {
                let nsk = Key::from_str(&ns);
                if !ret.has(&nsk) {
                    ret.set(nsk.clone(), Value::Arr(PArray::new()));
                }
                if let Some(Value::Arr(a)) = ret.get_mut(&nsk) {
                    a.set(Key::from_str(&directive), v);
                }
            };
            if array.get_s(&format!("Null_{skey}")).is_some_and(|v| v.truthy()) {
                set(&mut ret, Value::Null);
                continue;
            }
            match array.get_s(&skey) {
                None | Some(Value::Null) => continue,
                Some(v) => set(&mut ret, v.clone()),
            }
        }
        ret
    }

    /// Loads configuration values from $_GET/$_POST that were posted via ConfigForm
    pub fn load_array_from_form(array: &PArray<Value>, index: Option<&str>, allowed: Option<&[&str]>, schema: Option<Rc<ConfigSchema>>) -> Rc<Config> {
        let ret = Config::prepare_array_from_form(array, index, allowed, schema.as_deref());
        Config::create(ConfigInput::Array(ret), schema)
    }

    /// Merges in configuration values from $_GET/$_POST to object. NOT STATIC.
    pub fn merge_array_from_form(&self, array: &PArray<Value>, index: Option<&str>, allowed: Option<&[&str]>) {
        let ret = Config::prepare_array_from_form(array, index, allowed, Some(&self.def));
        self.load_array(&ret);
    }

    /// Loads configuration values from an ini file
    pub fn load_ini(&self, filename: &str) {
        if self.is_finalized(Some("Cannot load directives after finalization")) {
            return;
        }
        let array = crate::php_ini::parse_ini_file(filename);
        self.load_array(&array);
    }

    /// Checks whether or not the configuration object is finalized.
    pub fn is_finalized(&self, error: Option<&str>) -> bool {
        if self.finalized.get() {
            if let Some(e) = error {
                self.trigger_error(e, Level::UserError);
            }
        }
        self.finalized.get()
    }

    /// Finalizes configuration only if auto finalize is on and not already finalized
    pub fn auto_finalize(&self) {
        if self.auto_finalize.get() {
            self.finalize();
        } else {
            self.plist.squash(true);
        }
    }

    /// Finalizes a configuration object, prohibiting further change
    pub fn finalize(&self) {
        self.finalized.set(true);
        self.parser.set(false);
    }

    /// Produces a nicely formatted error message: E_USER_ERROR throws an Exception, the rest are
    /// triggered (the " invoked on line N in file F" suffix of chatty mode has no Rust equivalent)
    fn trigger_error(&self, msg: &str, no: Level) {
        if no == Level::UserError {
            php::throw("Exception", msg);
        }
        php::trigger_error(msg, no);
    }

    /// the property list (for `inherit()` and the printer)
    pub fn plist(&self) -> &Rc<PropertyList> {
        &self.plist
    }
}

fn check_optimized(current: Option<bool>, optimized: bool, chatty: bool) {
    match current {
        None => {
            let extra = if chatty { " (try flushing your cache)" } else { "" };
            crate::exception::throw(format!("Optimization status of definition is unknown{extra}"));
        }
        Some(o) if o != optimized => {
            let msg = if optimized { "optimized" } else { "unoptimized" };
            let extra = if chatty {
                format!(" (this backtrace is for the first inconsistent call, which was for a {msg} raw definition)")
            } else {
                String::new()
            };
            crate::exception::throw(format!("Inconsistent use of optimized and unoptimized raw definition retrievals{extra}"));
        }
        _ => {}
    }
}

/// `implode(', ', array_keys($lookup))`
fn listify(lookup: &PArray<bool>) -> String {
    lookup.keys().map(|k| k.as_string()).collect::<Vec<_>>().join(", ")
}

/// `sha1()` as lowercase hex
pub fn sha1_hex(data: &str) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(data.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// PHP `serialize()` for configuration values (objects serialize as an empty `O:8:"stdClass"`)
pub fn serialize(v: &Value) -> String {
    match v {
        Value::Null => "N;".into(),
        Value::Bool(b) => format!("b:{};", *b as i32),
        Value::Int(i) => format!("i:{i};"),
        Value::Float(f) => format!("d:{};", php::float_to_string(*f).replace("E+", "E+")),
        Value::Str(s) => format!("s:{}:\"{}\";", s.len(), s),
        Value::Arr(a) => {
            let mut out = format!("a:{}:{{", a.len());
            for (k, x) in a.iter() {
                match k {
                    Key::I(i) => out.push_str(&format!("i:{i};")),
                    Key::S(s) => out.push_str(&format!("s:{}:\"{}\";", s.len(), s)),
                }
                out.push_str(&serialize(x));
            }
            out.push('}');
            out
        }
        Value::Obj(_) => "O:8:\"stdClass\":0:{}".into(),
    }
}
