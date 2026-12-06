//! SilverStripe\ORM\Connect\DBQueryBuilder: builds SQL text and parameters for the write queries
//! (SQLInsert, SQLUpdate, SQLDelete, SQLSelect) and the shared FROM / WHERE fragments; the SELECT
//! fragments are in queries/sql_select.rs.

use crate::orm::queries::sql_conditional_expression::{join_regex, SQLConditionalExpression};
use crate::orm::queries::sql_delete::SQLDelete;
use crate::orm::queries::sql_expression::SQLExpressionTrait;
use crate::orm::queries::sql_insert::SQLInsert;
use crate::orm::queries::sql_update::SQLUpdate;
use crate::orm::queries::sql_select::SQLSelect;
use crate::php_serialize::PhpValue;

/// The `$query` of buildSQL() (its instanceof switch)
#[derive(Clone, Copy)]
pub enum SQLQueryRef<'a> {
    /// An SQLDelete.
    Delete(&'a SQLDelete),
    /// An SQLInsert.
    Insert(&'a SQLInsert),
    /// An SQLUpdate.
    Update(&'a SQLUpdate),
    /// An SQLSelect.
    Select(&'a SQLSelect),
}

/// `SilverStripe\ORM\Connect\DBQueryBuilder`: stateless, its methods are associated functions.
pub struct DBQueryBuilder;

impl DBQueryBuilder {
    /// getSeparator()
    pub fn get_separator() -> &'static str {
        "\n "
    }

    /// buildSQL($query, &$parameters): None for an empty query
    pub fn build_sql(query: SQLQueryRef<'_>) -> Result<Option<(String, Vec<PhpValue>)>, String> {
        let mut parameters = vec![];
        let empty = match query {
            SQLQueryRef::Delete(q) => q.is_empty(),
            SQLQueryRef::Insert(q) => q.is_empty(),
            SQLQueryRef::Update(q) => q.is_empty(),
            SQLQueryRef::Select(q) => q.is_empty(),
        };
        if empty {
            return Ok(None);
        }
        let mut sql = match query {
            SQLQueryRef::Delete(q) => Self::build_delete_query(q, &mut parameters)?,
            SQLQueryRef::Insert(q) => Self::build_insert_query(q, &mut parameters),
            SQLQueryRef::Update(q) => Self::build_update_query(q, &mut parameters)?,
            SQLQueryRef::Select(q) => Self::build_select_query(q, &mut parameters)?,
        };
        if Self::should_build_trace_comment() {
            sql = Self::build_trace_comment() + &sql;
        }
        Ok(Some((sql, parameters)))
    }

    /// shouldBuildTraceComment(): SS_TRACE_DB_QUERY_ORIGIN, else the trace_query_origin config (false)
    fn should_build_trace_comment() -> bool {
        match std::env::var("SS_TRACE_DB_QUERY_ORIGIN") {
            Ok(v) => !v.is_empty() && v != "0" && v != "false",
            Err(_) => false,
        }
    }

    /// buildTraceComment(): there is no PHP backtrace to name the caller
    fn build_trace_comment() -> String {
        format!("/* Could not identify source of query */{}", Self::get_separator())
    }

    /// buildDeleteQuery()
    pub fn build_delete_query(query: &SQLDelete, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let mut sql = Self::build_delete_fragment(query);
        sql.push_str(&Self::build_from_fragment(query, parameters)?);
        sql.push_str(&Self::build_where_fragment(query, parameters));
        Ok(sql)
    }

    /// buildInsertQuery(): columns of every row, missing ones as NULL parameters
    pub fn build_insert_query(query: &SQLInsert, parameters: &mut Vec<PhpValue>) -> String {
        let nl = Self::get_separator();
        let into = query.get_into().unwrap_or_default();
        let columns = query.get_columns();
        let mut sql = format!("INSERT INTO {into}{nl}({})", columns.join(", "));
        sql.push_str(&format!("{nl}VALUES"));
        let mut row_parts = vec![];
        for row in query.get_rows() {
            let assignments = row.get_assignments();
            let mut parts = vec![];
            for column in &columns {
                if let Some((_, (assignment_sql, params))) = assignments.iter().find(|(c, _)| c == column) {
                    parts.push(assignment_sql.clone());
                    parameters.extend(params.iter().cloned());
                } else {
                    parts.push("?".to_string());
                    parameters.push(PhpValue::Null);
                }
            }
            row_parts.push(format!("({})", parts.join(", ")));
        }
        sql.push_str(nl);
        sql.push_str(&row_parts.join(&format!(",{nl}")));
        sql
    }

    /// buildUpdateQuery()
    pub fn build_update_query(query: &SQLUpdate, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let mut sql = Self::build_update_fragment(query, parameters)?;
        sql.push_str(&Self::build_where_fragment(query, parameters));
        Ok(sql)
    }

    /// buildDeleteFragment()
    pub fn build_delete_fragment(query: &SQLDelete) -> String {
        let mut text = "DELETE".to_string();
        let delete = query.get_delete();
        if !delete.is_empty() {
            text.push(' ');
            text.push_str(&delete.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(", "));
        }
        text
    }

    /// buildUpdateFragment()
    pub fn build_update_fragment(query: &SQLUpdate, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let nl = Self::get_separator();
        let mut text = format!("{nl}UPDATE {}", Self::get_table_with_joins(query, parameters, false)?);
        let mut parts = vec![];
        for (column, (assignment_sql, params)) in query.assignments() {
            parts.push(format!("{column} = {assignment_sql}"));
            parameters.extend(params.iter().cloned());
        }
        text.push_str(&format!("{nl}SET {}", parts.join(", ")));
        Ok(text)
    }

    /// buildFromFragment()
    pub fn build_from_fragment(query: &SQLConditionalExpression, parameters: &mut Vec<PhpValue>) -> Result<String, String> {
        let from = Self::get_table_with_joins(query, parameters, true)?;
        if from.is_empty() {
            return Ok(String::new());
        }
        Ok(format!("{}FROM {from}", Self::get_separator()))
    }

    /// buildWhereFragment()
    pub fn build_where_fragment(query: &SQLConditionalExpression, parameters: &mut Vec<PhpValue>) -> String {
        let mut where_parameters = vec![];
        let where_ = query.get_where_parameterised(&mut where_parameters);
        if where_.is_empty() {
            return String::new();
        }
        let connective = query.get_connective();
        parameters.extend(where_parameters);
        let nl = Self::get_separator();
        format!("{nl}WHERE ({})", where_.join(&format!("){nl}{connective} (")))
    }

    /// getTableWithJoins(): plain tables comma-separated, then the joins
    fn get_table_with_joins(query: &SQLConditionalExpression, parameters: &mut Vec<PhpValue>, allow_empty: bool) -> Result<String, String> {
        let mut join_parameters = vec![];
        let from = query.get_joins(&mut join_parameters);
        if from.is_empty() {
            if allow_empty {
                return Ok(String::new());
            }
            return Err("Query have at least one table to operate on.".into());
        }
        let mut tables = vec![];
        let mut joins = vec![];
        for (_, join_or_table) in from {
            if join_regex().is_match(&join_or_table) {
                joins.push(join_or_table);
            } else {
                tables.push(join_or_table);
            }
        }
        parameters.extend(join_parameters);
        Ok(format!("{} {}", tables.join(", "), joins.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::queries::sql_conditional_expression::pred;
    use crate::orm::queries::sql_write_expression::SQLWriteExpression;

    #[test]
    fn write_queries() {
        let u = SQLUpdate::create("\"Member\"", vec![("\"FirstName\"".into(), PhpValue::str("A"))], vec![pred("\"ID\"", PhpValue::Int(4))]).unwrap();
        let (sql, p) = u.sql().unwrap().unwrap();
        assert_eq!(sql, "\n UPDATE \"Member\" \n SET \"FirstName\" = ?\n WHERE (\"ID\" = ?)");
        assert_eq!(p, vec![PhpValue::str("A"), PhpValue::Int(4)]);

        let mut i = SQLInsert::create(Some("\"Member\""), vec![("\"ID\"".into(), PhpValue::Int(4))]).unwrap();
        i.add_row_values(vec![("\"Email\"".into(), PhpValue::str("x"))]).unwrap();
        let (sql, p) = i.sql().unwrap().unwrap();
        assert_eq!(sql, "INSERT INTO \"Member\"\n (\"ID\", \"Email\")\n VALUES\n (?, ?),\n (?, ?)");
        assert_eq!(p, vec![PhpValue::Int(4), PhpValue::Null, PhpValue::Null, PhpValue::str("x")]);
        i.assign_sql("\"Created\"", "NOW()").unwrap();
        assert_eq!(i.get_columns().len(), 3);

        let mut d = SQLDelete::create("\"Member\"", vec![pred("\"ID\"", PhpValue::Int(4))]).unwrap();
        d.rename_table("Member", "Member_Live");
        let (sql, _) = d.sql().unwrap().unwrap();
        assert_eq!(sql, "DELETE\n FROM \"Member_Live\" \n WHERE (\"ID\" = ?)");
        assert!(SQLDelete::default().sql().unwrap().is_none());
    }
}
