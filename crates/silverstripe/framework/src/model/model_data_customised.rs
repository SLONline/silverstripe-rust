//! SilverStripe\Model\ModelDataCustomised – ModelData::customise(): an object seen through another one, whose
//! fields and methods win over the original's (forTemplate() stays the original's).

use std::rc::Rc;

use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `ModelDataCustomised`: an original object seen through a customising one.
pub struct ModelDataCustomised {
    /// The original object (`$original`).
    pub original: Value,
    /// The object whose fields and methods win (`$customised`).
    pub customised: Value,
}

impl ModelDataCustomised {
    /// getCustomisedModelData()
    pub fn get_customised_model_data(&self) -> &Value {
        &self.customised
    }
}

/// ModelData::customise($data): the original seen through `data` (an ArrayData for an array)
pub fn customise(original: Value, data: Value) -> Value {
    Value::Obj(Rc::new(ModelDataCustomised { original, customised: data }))
}

impl ViewData for ModelDataCustomised {
    /// __call / __get / obj(): the customised object when it has the field or method (customisedHas()),
    /// else the original
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.customised.call(name, args, r).or_else(|| self.original.call(name, args, r))
    }
    /// a template step: both looked up by the name as it is spelled
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        self.customised.call_as(name, orig, args, r).or_else(|| self.original.call_as(name, orig, args, r))
    }
    /// forTemplate(): the original's
    fn for_template(&self, r: &Renderer) -> String {
        self.original.output(r)
    }
    fn raw_value(&self, r: &Renderer) -> Option<String> {
        match &self.original {
            Value::Obj(o) => o.raw_value(r),
            v => Some(v.raw(r)),
        }
    }
    fn exists(&self) -> bool {
        self.original.truthy()
    }
    fn items(&self) -> Option<Vec<Value>> {
        match &self.original {
            Value::List(l) => Some(l.as_ref().clone()),
            Value::Obj(o) => o.items(),
            _ => None,
        }
    }
}
