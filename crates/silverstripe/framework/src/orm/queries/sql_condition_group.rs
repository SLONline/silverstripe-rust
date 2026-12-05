//! SilverStripe\ORM\Queries\SQLConditionGroup: a where-condition that builds its own SQL

use crate::php_serialize::PhpValue;

pub trait SQLConditionGroup: std::fmt::Debug {
    /// conditionSQL(&$parameters)
    fn condition_sql(&self, parameters: &mut Vec<PhpValue>) -> String;
}
