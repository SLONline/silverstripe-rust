//! `SilverStripe\Model\ModelDataDebugger`: `$Debug` – the public methods and the fields of a ModelData.
//! PHP reads them by reflection; here the class gives its list (`ViewData::debug_info()`), the one of
//! ArrayData as PHP's reflection prints it.

use crate::view::value::{Value, ViewData};

/// What the debugger reads of an object: its class, its public methods (name and the reflected
/// parameters, as ModelDataDebugger prints them), its fields (`toMap()`, None without the method)
pub struct DebugInfo {
    /// The object's class name.
    pub class: String,
    /// Its public methods, formatted as ModelDataDebugger prints them.
    pub methods: Vec<String>,
    /// Its fields (`toMap()` keys), None when the object has no `toMap()`.
    pub fields: Option<Vec<String>>,
}

/// The public methods of ArrayData (ModelData, Extensible, Injectable, Configurable) in allMethodNames()
/// order, with the parameters as ReflectionParameter::__toString() gives them
pub const ARRAY_DATA_METHODS: &[&str] = &[
    "toMap",
    "getField <small>(Parameter #0 [ <required> string $fieldName ])</small>",
    "setField <small>(Parameter #0 [ <required> string $fieldName ], Parameter #1 [ <required> mixed $value ])</small>",
    "hasField <small>(Parameter #0 [ <required> string $fieldName ])</small>",
    "exists",
    "jsonSerialize",
    "array_to_object <small>(Parameter #0 [ <optional> $arr = NULL ])</small>",
    "setFailover <small>(Parameter #0 [ <required> SilverStripe\\Model\\ModelData $failover ])</small>",
    "getFailover",
    "getDynamicData <small>(Parameter #0 [ <required> string $field ])</small>",
    "setDynamicData <small>(Parameter #0 [ <required> string $field ], Parameter #1 [ <required> mixed $value ])</small>",
    "hasDynamicData <small>(Parameter #0 [ <required> string $field ])</small>",
    "getRequireSudoMode",
    "defineMethods",
    "customise <small>(Parameter #0 [ <required> SilverStripe\\Model\\ModelData|array $data ])</small>",
    "forTemplate",
    "getCustomisedObj",
    "setCustomisedObj <small>(Parameter #0 [ <required> SilverStripe\\Model\\ModelData $object ])</small>",
    "castingHelper <small>(Parameter #0 [ <required> string $field ])</small>",
    "renderWith <small>(Parameter #0 [ <required> $template ], Parameter #1 [ <optional> SilverStripe\\Model\\ModelData|array $customFields = [] ])</small>",
    "objCacheGet <small>(Parameter #0 [ <required> string $fieldName ], Parameter #1 [ <optional> array $arguments = [] ])</small>",
    "objCacheSet <small>(Parameter #0 [ <required> string $fieldName ], Parameter #1 [ <required> array $arguments ], Parameter #2 [ <required> mixed $value ])</small>",
    "objCacheClear",
    "obj <small>(Parameter #0 [ <required> string $fieldName ], Parameter #1 [ <optional> array $arguments = [] ], Parameter #2 [ <optional> bool $cache = false ])</small>",
    "hasValue <small>(Parameter #0 [ <required> string $field ], Parameter #1 [ <optional> array $arguments = [] ], Parameter #2 [ <optional> bool $cache = true ])</small>",
    "getStatusFlags <small>(Parameter #0 [ <optional> bool $cached = true ])</small>",
    "getStatusFlagMarkup <small>(Parameter #0 [ <optional> string $additionalCssClass = '' ])</small>",
    "getViewerTemplates <small>(Parameter #0 [ <optional> string $suffix = '' ])</small>",
    "Me",
    "CSSClasses <small>(Parameter #0 [ <optional> string $stopAtClass = 'SilverStripe\\\\Model\\\\ModelData' ])</small>",
    "Debug",
    "flushCache",
    "add_extension <small>(Parameter #0 [ <required> $classOrExtension ], Parameter #1 [ <optional> $extension = NULL ])</small>",
    "remove_extension <small>(Parameter #0 [ <required> $extension ])</small>",
    "get_extensions <small>(Parameter #0 [ <optional> $class = NULL ], Parameter #1 [ <optional> $includeArgumentString = false ])</small>",
    "get_extra_config_sources <small>(Parameter #0 [ <optional> $class = NULL ])</small>",
    "has_extension <small>(Parameter #0 [ <required> $classOrExtension ], Parameter #1 [ <optional> $requiredExtension = NULL ], Parameter #2 [ <optional> $strict = false ])</small>",
    "invokeWithExtensions <small>(Parameter #0 [ <required> $method ], Parameter #1 [ <optional> &...$arguments ])</small>",
    "extend <small>(Parameter #0 [ <required> $method ], Parameter #1 [ <optional> &...$arguments ])</small>",
    "getExtensionInstance <small>(Parameter #0 [ <required> $extension ])</small>",
    "hasExtension <small>(Parameter #0 [ <required> $extension ])</small>",
    "getExtensionInstances",
    "hasMethod <small>(Parameter #0 [ <required> $method ])</small>",
    "allMethodNames <small>(Parameter #0 [ <optional> $custom = false ])</small>",
    "create <small>(Parameter #0 [ <optional> ...$args ])</small>",
    "singleton <small>(Parameter #0 [ <optional> $class = NULL ])</small>",
    "config",
    "uninherited <small>(Parameter #0 [ <required> $name ])</small>",
];

/// `ModelDataDebugger`: renders `$Debug` from an object's `DebugInfo`.
pub struct ModelDataDebugger;

impl ModelDataDebugger {
    /// forTemplate($field): the methods and fields of the object, or whether it has the method / field
    pub fn for_template(info: &DebugInfo, field: Option<&str>, has_method: bool, has_field: bool) -> String {
        let class = &info.class;
        if let Some(field) = field.filter(|f| !f.is_empty() && *f != "0") {
            let mut s = format!("<b>Debugging Information for {class}->{field}</b><br/>");
            if has_method {
                s.push_str(&format!("Has method '{field}'<br/>"));
            }
            if has_field {
                s.push_str(&format!("Has field '{field}'<br/>"));
            }
            return s;
        }
        let mut debug = format!("<b>Debugging Information: all methods available in '{class}'</b><br/><ul>");
        for method in &info.methods {
            if !method.starts_with('_') {
                debug.push_str(&format!("<li>${method}</li>"));
            }
        }
        debug.push_str("</ul>");
        if let Some(fields) = &info.fields {
            debug.push_str(&format!("<b>Debugging Information: all fields available in '{class}'</b><br/><ul>"));
            for field in fields {
                debug.push_str(&format!("<li>${field}</li>"));
            }
            debug.push_str("</ul>");
        }
        debug
    }

    /// ModelData::Debug() of a template value: the debugger's output (HTML), None when the object gives no
    /// debug information
    pub fn debug(o: &dyn ViewData) -> Option<Value> {
        o.debug_info().map(|info| Value::html(Self::for_template(&info, None, false, false)))
    }
}
