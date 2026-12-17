//! Binding `screenbox-core` values to SQLite parameters (`SqlParameterDto` + `ExecuteNonQuery`).
//!
//! `screenbox-core` cannot name `rusqlite` (it depends on no database crate), so the DTO layer models a SQL
//! value as [`SqlValue`] and a named parameter as [`SqlParameter`]. This module is the other half: it turns
//! those into bound parameters exactly where upstream's
//! `ExecuteNonQuery(connection, sql, params SqlParameterDto[])` does (`DatabaseService.Schema.cs:583`), with
//! `@name` placeholders resolved through SQLite's own parameter index, the same way
//! `Microsoft.Data.Sqlite`'s `cmd.Parameters.AddWithValue("@mt", value)` resolves them.
//!
//! SQLite is dynamically typed, so a value binds by its storage class rather than by a column type:
//! `Integer` for `i64`/`i32`/`u32`/`bool` (as 0/1), `Real` for `f64`, `Text` for strings (UTF-8), `Blob` for
//! bytes and `Null` for [`SqlValue::Null`] (`DBNull.Value`).
//!
//! Use [`bind_parameters`] with [`Statement::raw_query`] for a query that returns rows; use
//! [`execute_with_parameters`] for statements that return none, which is the only shape upstream's
//! `ExecuteNonQuery` helper covers.

use rusqlite::Statement;
use rusqlite::types::Value;
use screenbox_core::models::{SqlParameter, SqlValue};

/// Maps a [`SqlValue`] onto SQLite's dynamic storage classes.
#[must_use]
pub fn to_sqlite_value(value: &SqlValue) -> Value {
    match value {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(number) => Value::Integer(*number),
        SqlValue::Real(number) => Value::Real(*number),
        SqlValue::Text(text) => Value::Text(text.clone()),
        SqlValue::Blob(bytes) => Value::Blob(bytes.clone()),
    }
}

/// The inverse of [`to_sqlite_value`], for reading a bound or stored value back as a [`SqlValue`].
#[must_use]
pub fn from_sqlite_value(value: Value) -> SqlValue {
    match value {
        Value::Null => SqlValue::Null,
        Value::Integer(number) => SqlValue::Integer(number),
        Value::Real(number) => SqlValue::Real(number),
        Value::Text(text) => SqlValue::Text(text),
        Value::Blob(bytes) => SqlValue::Blob(bytes),
    }
}

/// Binds named parameters onto a prepared statement (`cmd.Parameters.AddWithValue`).
///
/// Each parameter is looked up by its full `@name`, exactly as written in the SQL; a name that is not a
/// placeholder of the statement is `rusqlite::Error::InvalidParameterName`, which is what
/// `Microsoft.Data.Sqlite` reports too. A placeholder with no matching parameter stays SQL `NULL`, SQLite's
/// unbound default — the same as a caller that only adds parameters for some placeholders.
///
/// Every parameter bound through this function must be bound this way before the statement runs: that is
/// the contract of `Statement::raw_execute`/`raw_query` in `rusqlite`.
///
/// # Errors
///
/// Returns the driver error for a parameter name the statement does not declare.
pub fn bind_parameters(
    statement: &mut Statement<'_>,
    parameters: &[SqlParameter],
) -> Result<(), rusqlite::Error> {
    for parameter in parameters {
        let value = to_sqlite_value(&parameter.value);
        statement.raw_bind_parameter(parameter.name.as_str(), value)?;
    }
    Ok(())
}

/// Runs a statement that returns no rows, binding the named `parameters` first (`ExecuteNonQuery`).
///
/// ```rust,no_run
/// use screenbox_core::models::SqlParameter;
/// use screenbox_db::bind::execute_with_parameters;
/// # fn run(connection: &rusqlite::Connection) -> Result<(), rusqlite::Error> {
/// let changed = execute_with_parameters(
///     connection,
///     "DELETE FROM library_folders WHERE media_type = @mt;",
///     &[SqlParameter::new("@mt", 0)],
/// )?;
/// # let _ = changed;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns the driver error for a missing placeholder name or a failing statement.
pub fn execute_with_parameters(
    connection: &rusqlite::Connection,
    sql: &str,
    parameters: &[SqlParameter],
) -> Result<usize, rusqlite::Error> {
    let mut statement = connection.prepare(sql)?;
    bind_parameters(&mut statement, parameters)?;
    statement.raw_execute()
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    #[test]
    fn every_sql_value_kind_round_trips_through_sqlite() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        let cases = [
            SqlValue::Null,
            SqlValue::Integer(-42),
            SqlValue::Integer(i64::MAX),
            SqlValue::Real(1.5),
            SqlValue::Text("C:\\Music\\a.mp3".to_string()),
            SqlValue::Text(String::new()),
            SqlValue::Blob(vec![0, 1, 254, 255]),
        ];
        for (index, case) in cases.iter().enumerate() {
            let mut statement = connection.prepare("SELECT @value;").expect("prepare select");
            bind_parameters(&mut statement, &[SqlParameter::new("@value", case.clone())]).expect("bind");
            let mut rows = statement.raw_query();
            let row = rows.next().expect("one row").expect("row");
            let read: Value = row.get(0).expect("read back");
            assert_eq!(from_sqlite_value(read), *case, "case {index}: {case:?}");
        }
    }

    #[test]
    fn dto_conversions_widen_the_integer_types() {
        assert_eq!(to_sqlite_value(&SqlValue::from(7_i64)), Value::Integer(7));
        assert_eq!(to_sqlite_value(&SqlValue::from(-1_i32)), Value::Integer(-1));
        assert_eq!(
            to_sqlite_value(&SqlValue::from(u32::MAX)),
            Value::Integer(4_294_967_295)
        );
        assert_eq!(to_sqlite_value(&SqlValue::from(true)), Value::Integer(1));
        assert_eq!(to_sqlite_value(&SqlValue::from(false)), Value::Integer(0));
        assert_eq!(
            to_sqlite_value(&SqlValue::from("text")),
            Value::Text("text".to_string())
        );
        assert_eq!(to_sqlite_value(&SqlValue::Null), Value::Null);
    }

    #[test]
    fn execute_with_parameters_binds_a_named_placeholder() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        connection
            .execute_batch(
                "CREATE TABLE folders (path TEXT, media_type INTEGER);
                 INSERT INTO folders VALUES ('a', 0), ('b', 1), ('c', 0);",
            )
            .expect("seed");

        let changed = execute_with_parameters(
            &connection,
            "DELETE FROM folders WHERE media_type = @mt;",
            &[SqlParameter::new("@mt", 0)],
        )
        .expect("delete music folders");
        assert_eq!(changed, 2);
        let remaining: Vec<String> = connection
            .prepare("SELECT path FROM folders ORDER BY path;")
            .expect("prepare")
            .query_map([], |row| row.get(0))
            .expect("query")
            .collect::<Result<_, _>>()
            .expect("collect");
        assert_eq!(remaining, vec!["b".to_string()]);
    }

    #[test]
    fn an_unknown_parameter_name_is_an_error() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        let error = execute_with_parameters(&connection, "SELECT 1;", &[SqlParameter::new("@missing", 1)])
            .expect_err("the placeholder does not exist");
        assert!(
            matches!(error, rusqlite::Error::InvalidParameterName(ref name) if name == "@missing"),
            "{error:?}"
        );
    }

    #[test]
    fn an_unbound_placeholder_reads_as_null() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        let mut statement = connection.prepare("SELECT @absent;").expect("prepare");
        bind_parameters(&mut statement, &[]).expect("nothing to bind");
        let mut rows = statement.raw_query();
        let row = rows.next().expect("one row").expect("row");
        let read: Value = row.get(0).expect("unbound parameters are NULL");
        assert_eq!(read, Value::Null);
    }
}
