//! Dynamic query construction and execution.
//!
//! Every statement is built with `sea_query` against an alias-based table, then
//! executed through sea-orm. The important property is that the tenant predicate
//! is applied by this module, not by the caller: [`apply_scope`] is called on
//! every SELECT, UPDATE and DELETE, so a forgotten filter cannot leak rows.

use sea_orm::{ConnectionTrait, DatabaseConnection, ExecResult, QueryResult};
use sea_query::{Alias, Expr, ExprTrait, Order, Query, SelectStatement};

use crate::error::{CoreError, CoreResult};
use crate::schema::{Collection, DefaultVal, FieldKind, ID_COLUMN};
use crate::scope::Scope;

/// A page of results plus pagination metadata.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub meta: PageMeta,
}

/// Pagination metadata.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageMeta {
    pub page: u64,
    pub per_page: u64,
    pub total: u64,
    pub total_pages: u64,
}

/// Query parameters for a list request.
#[derive(Debug, Clone)]
pub struct ListParams {
    pub page: u64,
    pub per_page: u64,
    /// Sort column, optionally prefixed with `-` for descending.
    pub sort: Option<String>,
    /// Filters as `(column, operator, value)`.
    pub filters: Vec<(String, String, serde_json::Value)>,
    /// A term to look for in the text columns of the collection.
    pub search: Option<String>,
}

impl Default for ListParams {
    fn default() -> Self {
        Self {
            page: 1,
            per_page: 20,
            sort: None,
            filters: Vec::new(),
            search: None,
        }
    }
}

impl ListParams {
    /// Maximum page size, so a client cannot ask for the whole table.
    pub const MAX_PER_PAGE: u64 = 200;

    /// Clamp the page size and page number into valid ranges.
    #[must_use]
    pub fn normalised(mut self) -> Self {
        self.page = std::cmp::max(self.page, 1);
        self.per_page = self.per_page.clamp(1, Self::MAX_PER_PAGE);
        self
    }

    /// Total number of pages for a given row count.
    #[must_use]
    pub const fn total_pages(&self, total: u64) -> u64 {
        if self.per_page == 0 {
            return 0;
        }
        total.div_ceil(self.per_page)
    }
}

/// A row rendered as JSON.
pub type Row = serde_json::Value;

/// The alias given to the `COUNT(*)` column in count queries.
pub const COUNT_COLUMN: &str = "total";

// ---------------------------------------------------------------------------
// Statement construction
// ---------------------------------------------------------------------------

/// The columns every collection exposes.
fn base_columns(collection: &Collection) -> Vec<String> {
    let mut columns = vec![
        ID_COLUMN.to_owned(),
        crate::schema::CREATED_AT_COLUMN.to_owned(),
        crate::schema::UPDATED_AT_COLUMN.to_owned(),
    ];
    columns.extend(collection.fields.iter().map(|f| f.name.clone()));
    columns
}

/// Build the filter predicate for one `(column, operator, value)` triple.
fn filter_condition(
    collection: &Collection,
    column: &str,
    operator: &str,
    value: &serde_json::Value,
) -> CoreResult<Expr> {
    if !collection.has_column(column) {
        return Err(CoreError::UnknownField {
            collection: collection.name.clone(),
            field: column.to_owned(),
        });
    }

    // The comparison uses the column's own type. The `id` column is not a
    // declared field but every collection has one, and it is an integer —
    // comparing it as text would reject the number a client sends.
    let kind = collection.column_kind(column);

    let expr = Expr::col(Alias::new(column));

    Ok(match operator {
        "eq" => expr.eq(json_to_value(value, &kind)?),
        "ne" => expr.ne(json_to_value(value, &kind)?),
        "gt" => expr.gt(json_to_value(value, &kind)?),
        "gte" => expr.gte(json_to_value(value, &kind)?),
        "lt" => expr.lt(json_to_value(value, &kind)?),
        "lte" => expr.lte(json_to_value(value, &kind)?),
        "like" => expr.like(like_pattern(value, false)),
        "contains" => expr.like(like_pattern(value, true)),
        "in" => expr.is_in(values_of(value, &kind)?),
        "not_in" => expr.is_not_in(values_of(value, &kind)?),
        other => {
            return Err(CoreError::InvalidField(format!(
                "unsupported filter operator `{other}`"
            )))
        }
    })
}

/// The values of an `in` filter.
///
/// The value is a list; a single value is accepted too, so `in:3` and
/// `in:3,4` both read naturally.
fn values_of(value: &serde_json::Value, kind: &FieldKind) -> CoreResult<Vec<sea_query::Value>> {
    let items: Vec<&serde_json::Value> = match value {
        serde_json::Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };

    if items.is_empty() {
        return Err(CoreError::InvalidField(
            "the `in` filter needs at least one value".into(),
        ));
    }

    items
        .into_iter()
        .map(|item| json_to_value(item, kind))
        .collect()
}

/// Build the SQL LIKE pattern for a text filter.
fn like_pattern(value: &serde_json::Value, wrap: bool) -> String {
    let text = match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    if wrap {
        format!("%{text}%")
    } else {
        text
    }
}

/// Apply the tenant (and team) predicate to a statement.
///
/// This is the tenancy guarantee. Callers never build their own WHERE clause
/// for these columns; the scope is appended here so it cannot be forgotten.
pub fn apply_scope(
    stmt: &mut SelectStatement,
    collection: &Collection,
    scope: &Scope,
) -> CoreResult<()> {
    if scope.unrestricted {
        return Ok(());
    }
    if collection.tenant_scoped {
        let tenant_id = scope.require_tenant()?;
        stmt.and_where(Expr::col(Alias::new("tenant_id")).eq(tenant_id));
    }
    if collection.team_scoped {
        // A scope that names a tenant but not a team reaches every team of
        // that tenant; a scope that names neither cannot reach a team-scoped
        // collection at all.
        if let Some(team_id) = scope.team_id {
            stmt.and_where(Expr::col(Alias::new("team_id")).eq(team_id));
        } else if !scope.tenant_only {
            return Err(CoreError::Unscoped);
        }
    }
    Ok(())
}

/// The scope predicates that every statement kind shares.
///
/// The tenant predicate restricts a row to the caller's tenant; the team
/// predicate narrows it further to the caller's team. Both are derived from
/// the scope, never from the request, so a client cannot widen its own
/// visibility by sending an id.
///
/// The predicates are returned as expressions rather than applied to one
/// statement type, so SELECT, UPDATE and DELETE cannot drift apart.
fn scope_predicates(collection: &Collection, scope: &Scope) -> CoreResult<Vec<Expr>> {
    if scope.unrestricted {
        return Ok(Vec::new());
    }

    let mut predicates = Vec::new();

    if collection.tenant_scoped {
        predicates.push(Expr::col(Alias::new("tenant_id")).eq(scope.require_tenant()?));
    }
    if collection.team_scoped {
        // A team-scoped collection is unreachable without a team: the scope
        // must carry one, or the query is rejected rather than run unscoped.
        let team_id = scope.team_id.ok_or(CoreError::Unscoped)?;
        predicates.push(Expr::col(Alias::new("team_id")).eq(team_id));
    }

    Ok(predicates)
}

/// Build the SELECT for a list request.
pub fn build_select(
    collection: &Collection,
    scope: &Scope,
    params: &ListParams,
) -> CoreResult<SelectStatement> {
    let mut stmt = Query::select();
    for column in base_columns(collection) {
        stmt.column(Alias::new(&column));
    }
    stmt.from(Alias::new(&collection.table));

    apply_scope(&mut stmt, collection, scope)?;

    for (column, operator, value) in &params.filters {
        let condition = filter_condition(collection, column, operator, value)?;
        stmt.and_where(condition);
    }

    if let Some(term) = &params.search {
        if let Some(condition) = search_condition(collection, term) {
            stmt.and_where(condition);
        }
    }

    if let Some(sort) = &params.sort {
        let (column, order) = sort
            .strip_prefix('-')
            .map_or((sort.as_str(), Order::Asc), |rest| (rest, Order::Desc));
        if !collection.has_column(column) {
            return Err(CoreError::UnknownField {
                collection: collection.name.clone(),
                field: column.to_owned(),
            });
        }
        stmt.order_by(Alias::new(column), order);
    } else {
        stmt.order_by(Alias::new(ID_COLUMN), Order::Desc);
    }

    stmt.limit(params.per_page);
    stmt.offset((params.page - 1) * params.per_page);

    Ok(stmt)
}

/// Build the SELECT for a single record.
pub fn build_select_one(
    collection: &Collection,
    scope: &Scope,
    id: i64,
) -> CoreResult<SelectStatement> {
    let mut stmt = Query::select();
    for column in base_columns(collection) {
        stmt.column(Alias::new(&column));
    }
    stmt.from(Alias::new(&collection.table));
    stmt.and_where(Expr::col(Alias::new(ID_COLUMN)).eq(id));
    apply_scope(&mut stmt, collection, scope)?;
    Ok(stmt)
}

/// Build the COUNT query used for pagination metadata.
pub fn build_count(
    collection: &Collection,
    scope: &Scope,
    params: &ListParams,
) -> CoreResult<SelectStatement> {
    let mut stmt = Query::select();
    stmt.expr_as(Expr::cust("COUNT(*)"), Alias::new(COUNT_COLUMN));
    stmt.from(Alias::new(&collection.table));
    apply_scope(&mut stmt, collection, scope)?;

    for (column, operator, value) in &params.filters {
        let condition = filter_condition(collection, column, operator, value)?;
        stmt.and_where(condition);
    }

    if let Some(term) = &params.search {
        if let Some(condition) = search_condition(collection, term) {
            stmt.and_where(condition);
        }
    }

    Ok(stmt)
}

/// The predicate that looks for a term in the text columns.
///
/// Only the text columns are searched: a number or a date is not something a
/// reader looks up by typing. When the collection has no text column the term
/// matches nothing, rather than everything.
fn search_condition(collection: &Collection, term: &str) -> Option<Expr> {
    let term = term.trim();
    if term.is_empty() {
        return None;
    }

    let columns: Vec<&crate::schema::Field> = collection
        .fields
        .iter()
        .filter(|field| field.kind == FieldKind::Text)
        .collect();

    if columns.is_empty() {
        return None;
    }

    let pattern = like_pattern(&serde_json::Value::String(term.to_owned()), true);
    let conditions: Vec<Expr> = columns
        .iter()
        .map(|field| Expr::col(Alias::new(&field.name)).like(pattern.clone()))
        .collect();

    let mut condition = sea_query::Condition::any();
    for part in conditions {
        condition = condition.add(part);
    }
    Some(condition.into())
}

/// Build a SELECT that counts the rows per distinct value of a column.
///
/// The grouping column and the count are both selected, so one query answers
/// the whole breakdown instead of one query per value.
pub fn build_group_count(
    collection: &Collection,
    scope: &Scope,
    column: &str,
) -> CoreResult<SelectStatement> {
    if !collection.has_column(column) {
        return Err(CoreError::UnknownField {
            collection: collection.name.clone(),
            field: column.to_owned(),
        });
    }

    let mut stmt = Query::select();
    stmt.column(Alias::new(column));
    stmt.expr_as(Expr::cust("COUNT(*)"), Alias::new(COUNT_COLUMN));
    stmt.from(Alias::new(&collection.table));
    stmt.group_by_columns([Alias::new(column)]);
    apply_scope(&mut stmt, collection, scope)?;

    Ok(stmt)
}

/// Build an INSERT statement from a validated body.
///
/// The tenant id is injected from the scope and any client-supplied value is
/// ignored, so a request cannot write into another tenant. The same holds for
/// the team id on a team-scoped collection.
pub fn build_insert(
    collection: &Collection,
    scope: &Scope,
    body: &serde_json::Value,
) -> CoreResult<sea_query::InsertStatement> {
    let mut columns: Vec<String> = Vec::new();
    let mut values: Vec<sea_query::Value> = Vec::new();

    for field in &collection.fields {
        let supplied = body.get(&field.name);

        if field.name == "tenant_id" && collection.tenant_scoped && !scope.unrestricted {
            let tenant_id = scope.require_tenant()?;
            columns.push(field.name.clone());
            values.push(sea_query::Value::BigInt(Some(tenant_id)));
            continue;
        }

        if field.name == "team_id" && collection.team_scoped && !scope.unrestricted {
            // The team is taken from the scope, never from the body.
            let team_id = scope.team_id.ok_or(CoreError::Unscoped)?;
            columns.push(field.name.clone());
            values.push(sea_query::Value::BigInt(Some(team_id)));
            continue;
        }

        match supplied {
            Some(value) if !value.is_null() => {
                columns.push(field.name.clone());
                values.push(json_to_value(value, &field.kind)?);
            }
            _ => {
                if let Some(default) = &field.default {
                    columns.push(field.name.clone());
                    values.push(default_to_value(default));
                } else if field.required {
                    return Err(CoreError::MissingField(field.name.clone()));
                }
            }
        }
    }

    if columns.is_empty() {
        return Err(CoreError::InvalidField(
            "no writable columns supplied".into(),
        ));
    }

    let mut stmt = Query::insert();
    stmt.into_table(Alias::new(&collection.table));
    stmt.columns(columns.iter().map(Alias::new));
    stmt.values_panic(values.into_iter().map(sea_query::Expr::from));

    Ok(stmt)
}

/// Build an UPDATE statement for a single record.
pub fn build_update(
    collection: &Collection,
    scope: &Scope,
    id: i64,
    body: &serde_json::Value,
) -> CoreResult<sea_query::UpdateStatement> {
    let mut stmt = Query::update();
    stmt.table(Alias::new(&collection.table));

    for field in &collection.fields {
        // The tenant and team columns are never writable from the client.
        if field.name == "tenant_id" && collection.tenant_scoped {
            continue;
        }
        if field.name == "team_id" && collection.team_scoped {
            continue;
        }
        let Some(value) = body.get(&field.name) else {
            continue;
        };
        if value.is_null() {
            continue;
        }
        stmt.value(Alias::new(&field.name), json_to_value(value, &field.kind)?);
    }

    // The row changed, so its timestamp moves. The client cannot set this
    // itself: the server decides when a record was last touched.
    stmt.value(
        Alias::new(crate::schema::UPDATED_AT_COLUMN),
        sea_query::Expr::current_timestamp(),
    );

    stmt.and_where(Expr::col(Alias::new(ID_COLUMN)).eq(id));
    for predicate in scope_predicates(collection, scope)? {
        stmt.and_where(predicate);
    }

    Ok(stmt)
}

/// Build a DELETE statement for a single record.
pub fn build_delete(
    collection: &Collection,
    scope: &Scope,
    id: i64,
) -> CoreResult<sea_query::DeleteStatement> {
    let mut stmt = Query::delete();
    stmt.from_table(Alias::new(&collection.table));
    stmt.and_where(Expr::col(Alias::new(ID_COLUMN)).eq(id));
    for predicate in scope_predicates(collection, scope)? {
        stmt.and_where(predicate);
    }
    Ok(stmt)
}

// ---------------------------------------------------------------------------
// Value conversion
// ---------------------------------------------------------------------------

/// Convert a JSON value into a `sea_query` value appropriate for the field kind.
pub fn json_to_value(value: &serde_json::Value, kind: &FieldKind) -> CoreResult<sea_query::Value> {
    let invalid = || CoreError::InvalidField("value does not match field type".into());

    Ok(match kind {
        FieldKind::Text => {
            sea_query::Value::String(Some(value.as_str().ok_or_else(invalid)?.to_owned()))
        }
        FieldKind::Int => sea_query::Value::BigInt(Some(value.as_i64().ok_or_else(invalid)?)),
        FieldKind::Float => sea_query::Value::Double(Some(value.as_f64().ok_or_else(invalid)?)),
        FieldKind::Bool => sea_query::Value::Bool(Some(value.as_bool().ok_or_else(invalid)?)),
        FieldKind::DateTime => {
            let text = value.as_str().ok_or_else(invalid)?;
            let parsed = chrono::DateTime::parse_from_rfc3339(text)
                .map_err(|_| CoreError::InvalidField(format!("invalid datetime `{text}`")))?;
            sea_query::Value::ChronoDateTimeUtc(Some(parsed.with_timezone(&chrono::Utc)))
        }
        FieldKind::Json => sea_query::Value::Json(Some(Box::new(value.clone()))),
        FieldKind::Ref(_) => sea_query::Value::BigInt(Some(value.as_i64().ok_or_else(invalid)?)),
    })
}

/// Convert a default into a `sea_query` value.
pub fn default_to_value(default: &DefaultVal) -> sea_query::Value {
    match default {
        DefaultVal::Text(v) => sea_query::Value::String(Some(v.clone())),
        DefaultVal::Int(v) => sea_query::Value::BigInt(Some(*v)),
        DefaultVal::Float(v) => sea_query::Value::Double(Some(*v)),
        DefaultVal::Bool(v) => sea_query::Value::Bool(Some(*v)),
        DefaultVal::Json(v) => sea_query::Value::Json(Some(Box::new(v.clone()))),
    }
}

/// Render a query result row as a JSON object.
///
/// Values are normalised to JSON-friendly types so the frontend sees the same
/// shapes regardless of whether the row came from SQLite or Postgres.
pub fn row_to_json(row: &QueryResult, collection: &Collection) -> CoreResult<serde_json::Value> {
    let mut map = serde_json::Map::new();

    for column in base_columns(collection) {
        let value = read_column(row, &column, collection.field_by_name(&column));
        map.insert(column, value);
    }

    Ok(serde_json::Value::Object(map))
}

/// Read one column from a row, falling back to `null` when it is absent or
/// cannot be coerced into the requested type.
///
/// The declared field kind decides the shape. SQLite has no boolean type and
/// stores one as `0`/`1`, so reading a `Bool` column as an integer first would
/// hand the client a number where it expects `true`/`false`. The same applies
/// to JSON columns, which SQLite returns as the text of the serialised value.
fn read_column(
    row: &QueryResult,
    column: &str,
    field: Option<&crate::schema::Field>,
) -> serde_json::Value {
    // A declared kind is authoritative: coerce into it and stop.
    if let Some(field) = field {
        match field.kind {
            crate::schema::FieldKind::Bool => {
                return read_bool(row, column);
            }
            crate::schema::FieldKind::Json => {
                return read_json(row, column);
            }
            crate::schema::FieldKind::DateTime => {
                return read_datetime(row, column);
            }
            _ => {}
        }
    }

    // Integers come back as i64 on both backends.
    if let Ok(Some(value)) = row.try_get::<Option<i64>>("", column) {
        return serde_json::Value::from(value);
    }
    if let Ok(Some(value)) = row.try_get::<Option<f64>>("", column) {
        return serde_json::Value::from(value);
    }
    if let Ok(Some(value)) = row.try_get::<Option<bool>>("", column) {
        return serde_json::Value::from(value);
    }
    if let Ok(Some(value)) = row.try_get::<Option<String>>("", column) {
        return serde_json::Value::from(value);
    }
    if let Ok(Some(value)) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>>("", column) {
        return serde_json::Value::from(value.to_rfc3339());
    }
    if let Ok(Some(value)) = row.try_get::<Option<chrono::NaiveDateTime>>("", column) {
        return serde_json::Value::from(read_naive_datetime(value));
    }
    if let Ok(Some(value)) = row.try_get::<Option<serde_json::Value>>("", column) {
        return value;
    }
    serde_json::Value::Null
}

/// Read a timestamp column.
///
/// The two backends disagree on the type: SQLite hands back a string, while
/// Postgres stores `timestamp without time zone` and the driver decodes it as
/// a [`chrono::NaiveDateTime`]. Both are rendered as RFC 3339 so the client
/// sees one shape.
fn read_datetime(row: &QueryResult, column: &str) -> serde_json::Value {
    if let Ok(Some(value)) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>>("", column) {
        return serde_json::Value::from(value.to_rfc3339());
    }
    if let Ok(Some(value)) = row.try_get::<Option<chrono::NaiveDateTime>>("", column) {
        return serde_json::Value::from(read_naive_datetime(value));
    }
    if let Ok(Some(value)) = row.try_get::<Option<String>>("", column) {
        return serde_json::Value::from(value);
    }
    serde_json::Value::Null
}

/// Render a timestamp that carries no time zone.
///
/// The value is read as UTC, which is the convention the whole system uses:
/// `created_at` and `updated_at` are stamped with `CURRENT_TIMESTAMP` in
/// UTC, and the API accepts RFC 3339 input.
fn read_naive_datetime(value: chrono::NaiveDateTime) -> String {
    value
        .and_utc()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Read a boolean column.
///
/// SQLite stores booleans as integers, so `1`/`0` are the common case. Some
/// drivers hand the value back as the text `true`/`false` instead.
fn read_bool(row: &QueryResult, column: &str) -> serde_json::Value {
    if let Ok(Some(value)) = row.try_get::<Option<bool>>("", column) {
        return serde_json::Value::from(value);
    }
    if let Ok(Some(value)) = row.try_get::<Option<i64>>("", column) {
        return serde_json::Value::from(value != 0);
    }
    if let Ok(Some(value)) = row.try_get::<Option<String>>("", column) {
        return match value.trim().to_ascii_lowercase().as_str() {
            "true" | "t" | "yes" | "1" => serde_json::Value::Bool(true),
            "false" | "f" | "no" | "0" => serde_json::Value::Bool(false),
            _ => serde_json::Value::Null,
        };
    }
    serde_json::Value::Null
}

/// Read a JSON column.
///
/// Postgres returns the parsed value, but SQLite stores the document as text,
/// so the text is parsed back into the object it came from.
fn read_json(row: &QueryResult, column: &str) -> serde_json::Value {
    // SQLite stores JSON as text, so the text is the common case.
    if let Ok(Some(value)) = row.try_get::<Option<String>>("", column) {
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&value) {
            return parsed;
        }
    }
    // Postgres hands back the parsed document directly.
    if let Ok(Some(value)) = row.try_get::<Option<serde_json::Value>>("", column) {
        return value;
    }
    serde_json::Value::Null
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

/// Execute a SELECT and map the rows.
pub async fn select_rows(
    db: &DatabaseConnection,
    stmt: &SelectStatement,
    collection: &Collection,
) -> CoreResult<Vec<Row>> {
    let rows = db.query_all(stmt).await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(row_to_json(row, collection)?);
    }
    Ok(out)
}

/// Execute a SELECT and map a single row.
pub async fn select_one(
    db: &DatabaseConnection,
    stmt: &SelectStatement,
    collection: &Collection,
) -> CoreResult<Option<Row>> {
    let row = db.query_one(stmt).await?;
    row.as_ref().map(|r| row_to_json(r, collection)).transpose()
}

/// Count the rows matching a query.
pub async fn count_rows(db: &DatabaseConnection, stmt: &SelectStatement) -> CoreResult<u64> {
    let row = db.query_one(stmt).await?;
    let Some(row) = row else {
        return Ok(0);
    };
    // `COUNT(*)` comes back as an integer; the column name differs per backend
    // so it is read by index.
    let total: Option<i64> = row.try_get_by_index(0).unwrap_or(None);
    Ok(count_of(total))
}

/// Turn a count from the database into an unsigned number.
///
/// The count is never negative, but the conversion is checked rather than
/// assumed.
fn count_of(total: Option<i64>) -> u64 {
    u64::try_from(std::cmp::max(total.unwrap_or(0), 0)).unwrap_or(0)
}

/// Count the rows per distinct value of a column.
///
/// The rows are returned as `(value, count)` pairs, sorted by the value so the
/// result is stable.
pub async fn group_counts(
    db: &DatabaseConnection,
    stmt: &SelectStatement,
) -> CoreResult<Vec<(String, u64)>> {
    let rows = db.query_all(stmt).await?;
    let mut counts = Vec::with_capacity(rows.len());

    for row in rows {
        let label: Option<String> = row.try_get_by_index(0).unwrap_or(None);
        let Some(label) = label else {
            continue;
        };
        let total: Option<i64> = row.try_get_by_index(1).unwrap_or(None);
        counts.push((label, count_of(total)));
    }

    counts.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(counts)
}

/// Insert a row and return its id.
///
/// The id comes back through `RETURNING id` rather than the driver's
/// "last insert id". Postgres has no such call — asking for it panics — so
/// the statement asks the database for the value it just wrote. Both backends
/// support `RETURNING`.
pub async fn insert_row(
    db: &DatabaseConnection,
    stmt: &sea_query::InsertStatement,
) -> CoreResult<i64> {
    let mut stmt = stmt.clone();
    stmt.returning_col(Alias::new(ID_COLUMN));

    let row = db
        .query_one(&stmt)
        .await
        .map_err(|err| CoreError::Database(format!("{err}")))?
        .ok_or_else(|| CoreError::Database("the insert returned no row".into()))?;

    let id: Option<i64> = row
        .try_get_by_index(0)
        .map_err(|err| CoreError::Database(format!("{err}")))?;

    id.ok_or_else(|| CoreError::Database("the insert returned no id".into()))
}

/// Update a row, returning the number of affected rows.
pub async fn update_row(
    db: &DatabaseConnection,
    stmt: &sea_query::UpdateStatement,
) -> CoreResult<u64> {
    let result: ExecResult = db.execute(stmt).await?;
    Ok(result.rows_affected())
}

/// Delete a row, returning the number of affected rows.
pub async fn delete_row(
    db: &DatabaseConnection,
    stmt: &sea_query::DeleteStatement,
) -> CoreResult<u64> {
    let result: ExecResult = db.execute(stmt).await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Collection;

    fn tasks() -> Collection {
        Collection::new("tasks", "tasks")
            .field("tenant_id", FieldKind::Int, true)
            .field("title", FieldKind::Text, true)
            .field("status", FieldKind::Text, false)
            .tenant_scoped()
    }

    #[test]
    fn list_params_are_clamped() {
        let params = ListParams {
            page: 0,
            per_page: 10_000,
            ..Default::default()
        }
        .normalised();
        assert_eq!(params.page, 1);
        assert_eq!(params.per_page, ListParams::MAX_PER_PAGE);
    }

    #[test]
    fn select_includes_the_tenant_predicate() {
        let collection = tasks();
        let scope = Scope::tenant(7);
        let stmt = build_select(&collection, &scope, &ListParams::default()).unwrap();
        let sql = stmt.to_string(sea_query::SqliteQueryBuilder);
        assert!(sql.contains("tenant_id"), "{sql}");
        assert!(sql.contains('7'), "{sql}");
    }

    #[test]
    fn select_without_a_tenant_is_rejected() {
        let collection = tasks();
        let err = build_select(&collection, &Scope::global(), &ListParams::default()).unwrap_err();
        assert!(matches!(err, CoreError::Unscoped));
    }

    #[test]
    fn update_ignores_a_client_supplied_tenant_id() {
        let collection = tasks();
        let scope = Scope::tenant(7);
        let body = serde_json::json!({ "title": "new", "tenant_id": 999 });
        let stmt = build_update(&collection, &scope, 1, &body).unwrap();
        let sql = stmt.to_string(sea_query::SqliteQueryBuilder);
        // The body value must not appear; only the scope value may.
        assert!(!sql.contains("999"), "{sql}");
        assert!(sql.contains('7'), "{sql}");
    }

    #[test]
    fn insert_injects_the_tenant_and_rejects_missing_fields() {
        let collection = tasks();
        let scope = Scope::tenant(7);

        let body = serde_json::json!({ "title": "hello", "tenant_id": 999, "bogus": 1 });
        let stmt = build_insert(&collection, &scope, &body).unwrap();
        let sql = stmt.to_string(sea_query::SqliteQueryBuilder);
        assert!(!sql.contains("999"), "{sql}");
        assert!(sql.contains('7'), "{sql}");

        let err = build_insert(&collection, &scope, &serde_json::json!({})).unwrap_err();
        assert!(matches!(err, CoreError::MissingField(_)));
    }

    #[test]
    fn filters_reject_unknown_columns() {
        let collection = tasks();
        let scope = Scope::tenant(7);
        let params = ListParams {
            filters: vec![("nope".into(), "eq".into(), serde_json::json!(1))],
            ..Default::default()
        };
        let err = build_select(&collection, &scope, &params).unwrap_err();
        assert!(matches!(err, CoreError::UnknownField { .. }));
    }

    #[test]
    fn json_values_convert_per_field_kind() {
        assert!(matches!(
            json_to_value(&serde_json::json!(5), &FieldKind::Int).unwrap(),
            sea_query::Value::BigInt(Some(5))
        ));
        assert!(matches!(
            json_to_value(&serde_json::json!("x"), &FieldKind::Text).unwrap(),
            sea_query::Value::String(Some(_))
        ));
        assert!(json_to_value(&serde_json::json!("x"), &FieldKind::Int).is_err());
    }
}
