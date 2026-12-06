//! `HTMLPurifier_VarParser_Native`: evaluates PHP code (`eval("\$var = $expr;")`) to get the value.
//! Rust cannot evaluate PHP, so only literal values pass through; an expression string throws the
//! VarParserException PHP throws for a fatal error in evaluated code.

use crate::php::Value;
use crate::var_parser::ParseImplementation;

/// `HTMLPurifier_VarParser_Native`
#[derive(Clone, Copy, Debug, Default)]
pub struct Native;

impl ParseImplementation for Native {
    fn class_name(&self) -> &'static str {
        "HTMLPurifier_VarParser_Native"
    }
    fn parse_implementation(&self, var: Value, _type: i64, _allow_null: bool) -> Value {
        self.eval_expression(var)
    }
}

impl Native {
    /// `evalExpression($expr)`
    pub fn eval_expression(&self, expr: Value) -> Value {
        match expr {
            Value::Str(_) => crate::var_parser_exception::throw("Fatal error in evaluated code"),
            v => v,
        }
    }
}
