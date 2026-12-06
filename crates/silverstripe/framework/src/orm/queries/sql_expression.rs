//! SilverStripe\ORM\Queries\SQLExpression: the text replacements every query carries and the
//! sql()/execute() steps that turn a query into SQL through the connection's query builder.

use crate::core::convert;
use crate::orm::connect::db_query_builder::{DBQueryBuilder, SQLQueryRef};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;

/// The protected `$replacementsOld` / `$replacementsNew` of SQLExpression
#[derive(Clone, Debug, Default)]
pub struct SQLExpression {
    /// `$replacementsOld`: the texts to replace.
    pub replacements_old: Vec<String>,
    /// `$replacementsNew`: their replacements.
    pub replacements_new: Vec<String>,
}

impl SQLExpression {
    /// replaceText($old, $new)
    pub fn replace_text(&mut self, old: &str, new: &str) {
        self.replacements_old.push(old.into());
        self.replacements_new.push(new.into());
    }

    /// renameTable($old, $new)
    pub fn rename_table(&mut self, old: &str, new: &str) {
        self.replace_text(&format!("`{old}`"), &format!("`{new}`"));
        self.replace_text(&format!("\"{old}\""), &format!("\"{new}\""));
        self.replace_text(&convert::symbol2sql(old, "."), &convert::symbol2sql(new, "."));
    }

    /// str_replace($this->replacementsOld, $this->replacementsNew, $sql): each pair in turn
    pub fn apply_replacements(&self, sql: &str) -> String {
        let mut sql = sql.to_string();
        for (old, new) in self.replacements_old.iter().zip(&self.replacements_new) {
            if !old.is_empty() {
                sql = sql.replace(old.as_str(), new);
            }
        }
        sql
    }
}

/// The abstract methods and the shared sql()/execute() of SQLExpression
pub trait SQLExpressionTrait {
    /// The SQLExpression base (its text replacements).
    fn expression(&self) -> &SQLExpression;
    /// The SQLExpression base, mutable.
    fn expression_mut(&mut self) -> &mut SQLExpression;
    /// isEmpty()
    fn is_empty(&self) -> bool;
    /// `$this` for DBQueryBuilder::buildSQL()'s instanceof switch
    fn query_ref(&self) -> SQLQueryRef<'_>;

    /// replaceText()
    fn replace_text(&mut self, old: &str, new: &str) {
        self.expression_mut().replace_text(old, new);
    }

    /// renameTable()
    fn rename_table(&mut self, old: &str, new: &str) {
        self.expression_mut().rename_table(old, new);
    }

    /// sql(&$parameters): DB::build_sql() then the replacements; None for an empty query
    fn sql(&self) -> Result<Option<(String, Vec<PhpValue>)>, String> {
        let Some((sql, params)) = DBQueryBuilder::build_sql(self.query_ref())? else {
            return Ok(None);
        };
        if sql.is_empty() {
            return Ok(None);
        }
        let sql = if self.expression().replacements_old.is_empty() { sql } else { self.expression().apply_replacements(&sql) };
        Ok(Some((sql, params)))
    }

    /// execute(): DB::prepared_query() of sql(); returns (affected rows, insert id)
    fn execute(&self, ds: &DataStore) -> Result<(u64, u64), String> {
        let (sql, params) = self.sql()?.unwrap_or_default();
        ds.prepared_exec(&sql, &params)
    }
}
