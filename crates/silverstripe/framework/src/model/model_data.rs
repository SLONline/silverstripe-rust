//! `SilverStripe\Model\ModelData`: the methods every model object has in a template. The data of an object is
//! its ViewData (`lookup()`); what ModelData adds on top is here: exists(), hasValue(), obj(), Me(),
//! CSSClasses(), Debug(), and the state of a ModelData (the `ModelData` struct an object embeds and gives with
//! ViewData::model_data()): the failover, the dynamic data, the customised object and the obj() cache.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::core::class_info::ClassInfo;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// The PHP class name `SilverStripe\Model\ModelData`.
pub const CLASS: &str = "SilverStripe\\Model\\ModelData";

/// The state of a ModelData. Interior mutability: a template holds its objects behind `Rc`, and PHP's setters
/// change the object itself.
#[derive(Clone, Default)]
pub struct ModelData {
    /// `$failover`: asked for what the object does not have (__get / __isset / its methods)
    failover: RefCell<Option<Value>>,
    /// `$dynamicData`, in the order set
    dynamic_data: RefCell<Vec<(String, Value)>>,
    /// `$customisedObject`
    customised_object: RefCell<Option<Value>>,
    /// `$objCache`: objCacheName() => the value
    obj_cache: RefCell<HashMap<String, Value>>,
}

impl ModelData {
    /// setFailover($failover)
    pub fn set_failover(&self, failover: Value) {
        *self.failover.borrow_mut() = Some(failover);
    }

    /// getFailover()
    pub fn get_failover(&self) -> Option<Value> {
        self.failover.borrow().clone()
    }

    /// hasField($fieldName) of a plain ModelData: a dynamic data field (the class's own properties are the
    /// fields of the Rust struct)
    pub fn has_field(&self, field: &str) -> bool {
        self.has_dynamic_data(field)
    }

    /// getField($fieldName) of a plain ModelData
    pub fn get_field(&self, field: &str) -> Option<Value> {
        self.get_dynamic_data(field)
    }

    /// setField($fieldName, $value) of a plain ModelData
    pub fn set_field(&self, field: &str, value: Value) {
        self.obj_cache_clear();
        self.set_dynamic_data(field, value);
    }

    /// getDynamicData($field)
    pub fn get_dynamic_data(&self, field: &str) -> Option<Value> {
        self.dynamic_data.borrow().iter().find(|(k, _)| k == field).map(|(_, v)| v.clone())
    }

    /// setDynamicData($field, $value)
    pub fn set_dynamic_data(&self, field: &str, value: Value) {
        self.obj_cache_clear();
        let mut d = self.dynamic_data.borrow_mut();
        match d.iter_mut().find(|(k, _)| k == field) {
            Some(e) => e.1 = value,
            None => d.push((field.to_string(), value)),
        }
    }

    /// hasDynamicData($field): `array_key_exists()` – a null value is there
    pub fn has_dynamic_data(&self, field: &str) -> bool {
        self.dynamic_data.borrow().iter().any(|(k, _)| k == field)
    }

    /// getCustomisedObj()
    pub fn get_customised_obj(&self) -> Option<Value> {
        self.customised_object.borrow().clone()
    }

    /// setCustomisedObj($object)
    pub fn set_customised_obj(&self, object: Value) {
        *self.customised_object.borrow_mut() = Some(object);
    }

    /// objCacheName(): md5 of the field, with var_export() of the arguments when there are any
    pub fn obj_cache_name(field: &str, args: &[PhpValue]) -> String {
        use md5::{Digest, Md5};
        let name = if args.is_empty() {
            field.to_string()
        } else {
            format!("{field}:{}", crate::dev::debug::var_export(&PhpValue::list(args.to_vec())))
        };
        Md5::digest(name.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// objCacheGet($fieldName, $arguments): None for a value not cached (or cached as null)
    pub fn obj_cache_get(&self, field: &str, args: &[PhpValue]) -> Option<Value> {
        self.obj_cache.borrow().get(&Self::obj_cache_name(field, args)).filter(|v| !matches!(v, Value::Null)).cloned()
    }

    /// objCacheSet($fieldName, $arguments, $value)
    pub fn obj_cache_set(&self, field: &str, args: &[PhpValue], value: Value) {
        self.obj_cache.borrow_mut().insert(Self::obj_cache_name(field, args), value);
    }

    /// objCacheClear()
    pub fn obj_cache_clear(&self) {
        self.obj_cache.borrow_mut().clear();
    }

    /// flushCache()
    pub fn flush_cache(&self) {
        self.obj_cache_clear();
    }
}

/// a template argument as the PHP value ViewLayerData passes (objCacheName())
pub fn php_arg(v: &Value, r: &Renderer) -> PhpValue {
    match v {
        Value::Null => PhpValue::Null,
        Value::Bool(b) => PhpValue::Bool(*b),
        Value::Int(i) => PhpValue::Int(*i),
        // an object is not rendered for its cache name
        Value::Obj(o) => PhpValue::Str(o.class_name().unwrap_or_default()),
        Value::List(_) => PhpValue::Str(crate::model::list::array_list::CLASS.into()),
        v => PhpValue::Str(v.raw(r)),
    }
}

/// A ModelData method of `value` (an object whose own lookup has no `name`); None when ModelData has none
pub fn method(value: &Value, o: &dyn ViewData, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
    let arg = |i: usize| args.get(i).map(|a| a.raw(r));
    Some(match name {
        // exists(): true unless the class says otherwise
        "exists" => Value::Bool(o.exists()),
        // obj($fieldName): the field cast to its object
        "obj" => {
            let field = arg(0)?;
            value.call_as(&field.to_ascii_lowercase(), &field, args.get(1..).unwrap_or(&[]), r).unwrap_or(Value::Null)
        }
        // hasValue($field): exists() of the casted object
        "hasvalue" => {
            let field = arg(0).unwrap_or_default();
            let v = value.call_as(&field.to_ascii_lowercase(), &field, &[], r).unwrap_or(Value::Null);
            Value::Bool(match &v {
                Value::Null => false,
                v => v.call("exists", &[], r).is_some_and(|e| e.truthy()),
            })
        }
        "cssclasses" => Value::text(css_classes(&o.class_name()?, arg(0).as_deref().unwrap_or(CLASS))),
        // the state of a ModelData
        "getfailover" => o.model_data()?.get_failover().unwrap_or(Value::Null),
        "setfailover" => {
            o.model_data()?.set_failover(args.first().cloned().unwrap_or(Value::Null));
            Value::Null
        }
        "getdynamicdata" => o.model_data()?.get_dynamic_data(&arg(0).unwrap_or_default()).unwrap_or(Value::Null),
        "hasdynamicdata" => Value::Bool(o.model_data()?.has_dynamic_data(&arg(0).unwrap_or_default())),
        // setDynamicData() / setField() / objCacheSet() / objCacheClear() / flushCache() return $this
        "setdynamicdata" => {
            o.model_data()?.set_dynamic_data(&arg(0).unwrap_or_default(), args.get(1).cloned().unwrap_or(Value::Null));
            value.clone()
        }
        "getcustomisedobj" => o.model_data()?.get_customised_obj().unwrap_or(Value::Null),
        "objcacheget" => {
            let rest: Vec<PhpValue> = args.get(1..).unwrap_or(&[]).iter().map(|a| php_arg(a, r)).collect();
            o.model_data()?.obj_cache_get(&arg(0).unwrap_or_default(), &rest).unwrap_or(Value::Null)
        }
        "objcacheclear" | "flushcache" => {
            o.model_data()?.obj_cache_clear();
            value.clone()
        }
        // hasMethod($method)
        "hasmethod" => {
            let m = arg(0).unwrap_or_default().to_ascii_lowercase();
            Value::Bool(o.debug_info().is_some_and(|d| d.methods.iter().any(|x| x.split(' ').next().is_some_and(|x| x.eq_ignore_ascii_case(&m)))))
        }
        // getStatusFlags(): none on a plain ModelData (an empty array → an empty ArrayList)
        "getstatusflags" => Value::List(std::rc::Rc::new(vec![])),
        // getViewerTemplates(): SSViewer::get_templates_by_class(static::class, '', ModelData) – a name, or an
        // `['type' => 'Includes', $name]` array (an ArrayData)
        "getviewertemplates" => {
            let class = o.class_name()?;
            let templates = crate::view::ss_viewer::get_templates_by_class(&class, &arg(0).unwrap_or_default(), Some(CLASS)).ok()?;
            Value::List(std::rc::Rc::new(
                templates
                    .into_iter()
                    .map(|(n, t)| match t {
                        Some(t) => crate::model::array_data::ArrayData::new([("type", Value::text(t)), ("0", Value::text(n))]).value(),
                        None => Value::text(n),
                    })
                    .collect(),
            ))
        }
        // forTemplate(): what `$Obj` outputs
        "fortemplate" => Value::html(o.for_template(r)),
        "debug" => return crate::model::model_data_debugger::ModelDataDebugger::debug(o),
        _ => return None,
    })
}

/// ModelData::forTemplate(): renderWith(getViewerTemplates()) of `item` (a ModelData of `class`); without a
/// template the render throws MissingTemplateException (Renderer::throw) and this gives ''
pub fn for_template(item: Value, class: &str, r: &Renderer) -> String {
    use crate::view::ss_viewer::{self, SSViewer};
    let templates = match ss_viewer::get_templates_by_class(class, "", Some(CLASS)) {
        Ok(t) => t,
        Err(e) => {
            r.throw("InvalidArgumentException", &e);
            return String::new();
        }
    };
    match SSViewer::new(r.engine, templates).process(r, item, Default::default()) {
        Ok(html) => html,
        Err(e) => {
            r.throw(crate::view::missing_template_exception::CLASS, &e.0);
            String::new()
        }
    }
}

/// CSSClasses($stopAtClass): the short names of the class and its parents below `stop_at_class`
pub fn css_classes(class: &str, stop_at_class: &str) -> String {
    let stop_classes: Vec<String> = ClassInfo::ancestry(stop_at_class).into_iter().map(|(_, c)| c).collect();
    let mut classes = vec![];
    for (_, c) in ClassInfo::ancestry(class).into_iter().rev() {
        if stop_classes.contains(&c) {
            break;
        }
        classes.push(c);
    }
    // Strip out namespaces
    let short: Vec<String> = classes.iter().map(|c| c.rsplit('\\').next().unwrap_or(c).to_string()).collect();
    crate::core::convert::raw2att(&short.join(" "))
}
