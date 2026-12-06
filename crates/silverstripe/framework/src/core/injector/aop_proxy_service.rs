//! `SilverStripe\Core\Injector\AopProxyService` – a proxy around a service that runs the
//! BeforeCallAspect handlers of a method before it and the AfterCallAspect handlers after it.

use std::collections::HashMap;
use std::sync::Arc;

use super::after_call_aspect::AfterCallAspect;
use super::before_call_aspect::BeforeCallAspect;
use crate::core::custom_methods::MethodObject;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\Injector\AopProxyService`: wraps a service with before/after call aspects.
#[derive(Default)]
pub struct AopProxyService {
    /// public $beforeCall: method => handlers
    pub before_call: HashMap<String, Vec<Arc<dyn BeforeCallAspect>>>,
    /// public $afterCall: method => handlers
    pub after_call: HashMap<String, Vec<Arc<dyn AfterCallAspect>>>,
    /// public $proxied
    pub proxied: Option<Arc<dyn MethodObject>>,
}

impl AopProxyService {
    /// A proxy with no proxied object and no aspects.
    pub fn new() -> AopProxyService {
        AopProxyService::default()
    }

    /// __call($method, $args): null when the proxied object has no such method
    pub fn call(&self, method: &str, args: Vec<PhpValue>) -> Result<PhpValue, String> {
        let Some(proxied) = self.proxied.as_ref() else { return Ok(PhpValue::Null) };
        // method_exists($this->proxied, $method)
        if !proxied.public_methods().iter().any(|m| m.eq_ignore_ascii_case(method)) {
            return Ok(PhpValue::Null);
        }
        let mut continue_call = true;
        let mut result = PhpValue::Null;
        if let Some(handlers) = self.before_call.get(method) {
            for handler in handlers {
                let mut alternate_return = PhpValue::Null;
                let proceed = handler.before_call(proxied.as_method_object(), method, &args, &mut alternate_return);
                if !proceed {
                    continue_call = false;
                    // if something is set in, use it
                    if !alternate_return.is_empty() {
                        result = alternate_return;
                    }
                }
            }
        }
        if continue_call {
            let mut call_args = args.clone();
            result = proxied.call_builtin(method, &mut call_args).unwrap_or(Ok(PhpValue::Null))?;
            if let Some(handlers) = self.after_call.get(method) {
                for handler in handlers {
                    let r = handler.after_call(proxied.as_method_object(), method, &args, &result);
                    if r != PhpValue::Null {
                        result = r;
                    }
                }
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::custom_methods::CustomMethods;

    struct Svc(CustomMethods);
    impl MethodObject for Svc {
        fn class(&self) -> String {
            "Test\\Svc".into()
        }
        fn custom_methods(&self) -> &CustomMethods {
            &self.0
        }
        fn public_methods(&self) -> Vec<String> {
            vec!["double".into()]
        }
        fn call_builtin(&self, method: &str, args: &mut Vec<PhpValue>) -> Option<Result<PhpValue, String>> {
            (method == "double").then(|| Ok(PhpValue::Int(args.first().map(|a| a.to_int()).unwrap_or(0) * 2)))
        }
        fn as_method_object(&self) -> &dyn MethodObject {
            self
        }
    }

    struct Block(bool);
    impl BeforeCallAspect for Block {
        fn before_call(&self, _: &dyn MethodObject, _: &str, _: &[PhpValue], alt: &mut PhpValue) -> bool {
            *alt = PhpValue::str("blocked");
            !self.0
        }
    }

    struct PlusOne;
    impl AfterCallAspect for PlusOne {
        fn after_call(&self, _: &dyn MethodObject, _: &str, _: &[PhpValue], result: &PhpValue) -> PhpValue {
            PhpValue::Int(result.to_int() + 1)
        }
    }

    #[test]
    fn before_and_after_like_php() {
        let mut p = AopProxyService::new();
        p.proxied = Some(Arc::new(Svc(CustomMethods::new())));
        assert_eq!(p.call("double", vec![PhpValue::Int(4)]).unwrap(), PhpValue::Int(8));
        assert_eq!(p.call("nope", vec![]).unwrap(), PhpValue::Null);
        p.after_call.insert("double".into(), vec![Arc::new(PlusOne)]);
        assert_eq!(p.call("double", vec![PhpValue::Int(4)]).unwrap(), PhpValue::Int(9));
        p.before_call.insert("double".into(), vec![Arc::new(Block(true))]);
        assert_eq!(p.call("double", vec![PhpValue::Int(4)]).unwrap(), PhpValue::str("blocked"));
        p.before_call.insert("double".into(), vec![Arc::new(Block(false))]);
        assert_eq!(p.call("double", vec![PhpValue::Int(4)]).unwrap(), PhpValue::Int(9));
    }
}
