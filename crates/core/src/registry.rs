//! The collection registry: the single source of truth for the domain shape.

use std::collections::HashMap;
use std::sync::Arc;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, Value};

use crate::error::{CoreError, CoreResult};
use crate::schema::{Collection, CollectionView};

/// An immutable, shareable map of collections.
#[derive(Debug, Clone)]
pub struct Registry {
    collections: Arc<HashMap<String, Collection>>,
    order: Arc<Vec<String>>,
}

impl Registry {
    pub fn new(collections: &[Collection]) -> Self {
        let mut map = HashMap::with_capacity(collections.len());
        let mut order = Vec::with_capacity(collections.len());
        for collection in collections {
            order.push(collection.name.clone());
            map.insert(collection.name.clone(), collection.clone());
        }
        Self {
            collections: Arc::new(map),
            order: Arc::new(order),
        }
    }

    /// Look up a collection by its API name.
    pub fn get(&self, name: &str) -> Option<&Collection> {
        self.collections.get(name)
    }

    /// Look up a collection or fail with [`CoreError::UnknownCollection`].
    pub fn require(&self, name: &str) -> CoreResult<&Collection> {
        self.get(name)
            .ok_or_else(|| CoreError::UnknownCollection(name.to_owned()))
    }

    pub fn contains(&self, name: &str) -> bool {
        self.collections.contains_key(name)
    }

    /// Collections in declaration order.
    pub fn iter(&self) -> impl Iterator<Item = &Collection> {
        self.order
            .iter()
            .filter_map(move |name| self.collections.get(name))
    }

    pub fn len(&self) -> usize {
        self.collections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.collections.is_empty()
    }

    /// Serialisable view of the whole registry, served by `GET /api/schema`.
    pub fn views(&self) -> Vec<CollectionView> {
        self.iter().map(Collection::view).collect()
    }

    /// The collections in the order their tables must be created.
    ///
    /// A collection may reference another one — `issues` points at `trackers` —
    /// and SQLite needs the referenced table to exist before the referencing
    /// one is created. The registry is therefore sorted so that every
    /// collection comes after the ones it references.
    ///
    /// Collections that take part in a cycle, or that reference a collection
    /// outside the registry, keep their declared order; the database rejects
    /// the reference rather than the boot.
    pub fn creation_order(&self) -> Vec<&Collection> {
        let mut ordered: Vec<&Collection> = Vec::with_capacity(self.len());
        let mut placed: std::collections::HashSet<&str> = std::collections::HashSet::new();

        for name in self.order.iter() {
            visit(self, name, &mut ordered, &mut placed, &mut Vec::new());
        }

        ordered
    }

    /// Create every table that does not exist yet.
    ///
    /// This runs at boot so a fresh SQLite file or an empty Postgres database
    /// comes up with the full schema without a separate migration step. Loco's
    /// own `migration` crate still owns the `users` table used by auth.
    ///
    /// Tables that already exist are *reconciled*: a column added to the
    /// registry since the table was created is appended with `ALTER TABLE`.
    /// Without this, a database created by an older build would silently miss
    /// the new column and every write to it would fail.
    pub async fn ensure_schema(&self, db: &DatabaseConnection) -> CoreResult<()> {
        let backend = db.get_database_backend();

        for collection in self.creation_order() {
            let stmt = collection.create_table_statement();
            let sql = match backend {
                DbBackend::Postgres => stmt.to_string(sea_query::PostgresQueryBuilder),
                DbBackend::Sqlite => stmt.to_string(sea_query::SqliteQueryBuilder),
                _ => stmt.to_string(sea_query::MysqlQueryBuilder),
            };
            tracing::debug!(%sql, "ensuring collection table");
            db.execute_unprepared(&sql)
                .await
                .map_err(|err| CoreError::Database(format!("{err}")))?;

            self.reconcile_columns(db, collection, backend).await?;
        }

        Ok(())
    }

    /// Append any column the registry declares but the table does not have.
    async fn reconcile_columns(
        &self,
        db: &DatabaseConnection,
        collection: &Collection,
        backend: DbBackend,
    ) -> CoreResult<()> {
        let existing = existing_columns(db, backend, &collection.table).await?;
        if existing.is_empty() {
            // The table was just created, so it already has every column.
            return Ok(());
        }

        for field in &collection.fields {
            if existing.iter().any(|name| name == &field.name) {
                continue;
            }

            let mut alter = sea_query::Table::alter();
            alter.table(sea_query::Alias::new(&collection.table));
            alter.add_column(sea_query::ColumnDef::new_with_type(
                sea_query::Alias::new(&field.name),
                field.kind.column_type(),
            ));

            let sql = match backend {
                DbBackend::Postgres => alter.to_string(sea_query::PostgresQueryBuilder),
                DbBackend::Sqlite => alter.to_string(sea_query::SqliteQueryBuilder),
                _ => alter.to_string(sea_query::MysqlQueryBuilder),
            };
            tracing::info!(
                collection = %collection.name,
                column = %field.name,
                "adding a missing column",
            );
            db.execute_unprepared(&sql)
                .await
                .map_err(|err| CoreError::Database(format!("{err}")))?;
        }

        Ok(())
    }
}

/// A depth-first walk over the references, emitting a collection only after
/// everything it points at.
fn visit<'a>(
    registry: &'a Registry,
    name: &str,
    ordered: &mut Vec<&'a Collection>,
    placed: &mut std::collections::HashSet<&'a str>,
    visiting: &mut Vec<String>,
) {
    if placed.contains(name) {
        return;
    }
    // A cycle: stop rather than recurse forever.
    if visiting.iter().any(|seen| seen == name) {
        return;
    }

    let Some(collection) = registry.get(name) else {
        return;
    };

    visiting.push(name.to_owned());
    for field in &collection.fields {
        if let Some(target) = field.reference() {
            visit(registry, target, ordered, placed, visiting);
        }
    }
    visiting.pop();

    placed.insert(collection.name.as_str());
    ordered.push(collection);
}

/// The columns a table currently has.
///
/// The query is written per backend: SQLite exposes `pragma_table_info` and
/// Postgres `information_schema.columns`. Both are aliased to `name` so the
/// row is read the same way.
///
/// Postgres is asked for the columns in the *current* schema rather than
/// `public`, because a deployment may put the tables somewhere else.
async fn existing_columns(
    db: &DatabaseConnection,
    backend: DbBackend,
    table: &str,
) -> CoreResult<Vec<String>> {
    let sql = match backend {
        DbBackend::Sqlite => "SELECT name FROM pragma_table_info(?)".to_owned(),
        DbBackend::Postgres => "SELECT column_name AS name FROM information_schema.columns \
             WHERE table_schema = current_schema() AND table_name = $1"
            .to_owned(),
        _ => return Ok(Vec::new()),
    };

    let statement =
        Statement::from_sql_and_values(backend, sql, [Value::String(Some(table.to_owned()))]);

    let rows = db
        .query_all_raw(statement)
        .await
        .map_err(|err| CoreError::Database(format!("{err}")))?;

    let mut names = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(name) = row.try_get::<Option<String>>("", "name").ok().flatten() else {
            continue;
        };
        names.push(name);
    }

    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::FieldKind;

    fn sample() -> Registry {
        Registry::new(&[Collection::new("tasks", "tasks")
            .field("tenant_id", FieldKind::Int, true)
            .field("title", FieldKind::Text, true)
            .unique_field("slug", FieldKind::Text, false)
            .tenant_scoped()])
    }

    #[test]
    fn lookups_are_case_sensitive_and_exact() {
        let registry = sample();
        assert!(registry.contains("tasks"));
        assert!(!registry.contains("Tasks"));
        assert!(!registry.contains("task"));
        assert!(registry.require("tasks").is_ok());
        assert!(matches!(
            registry.require("nope"),
            Err(CoreError::UnknownCollection(_))
        ));
    }

    #[test]
    fn registry_is_usable_as_a_shared_static() {
        let registry = sample();
        let cloned = registry.clone();
        assert_eq!(registry.len(), cloned.len());
        assert!(registry.get("tasks").unwrap().has_column("id"));
        assert!(registry.get("tasks").unwrap().has_column("created_at"));
        assert!(!registry.get("tasks").unwrap().has_column("nonsense"));
    }

    #[test]
    fn views_expose_field_metadata() {
        let registry = sample();
        let views = registry.views();
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].name, "tasks");
        assert_eq!(views[0].fields.len(), 3);
        assert_eq!(views[0].fields[1].name, "title");
        assert!(views[0].fields[1].required);
        assert_eq!(views[0].fields[2].kind, "text");
        assert!(views[0].fields[2].unique);
    }

    #[test]
    fn create_table_statement_is_valid_sql() {
        let collection = sample().get("tasks").unwrap().clone();
        let sql = collection
            .create_table_statement()
            .to_string(sea_query::SqliteQueryBuilder);
        assert!(sql.contains("CREATE TABLE"), "{sql}");
        assert!(sql.contains("tenant_id"), "{sql}");
        assert!(sql.contains("title"), "{sql}");
    }
}
