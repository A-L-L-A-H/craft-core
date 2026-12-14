//! The board's shape, read at runtime rather than compiled in.
//!
//! A board used to carry its shape in a list of migrations inside the binary. That made the
//! board fixed: a plugin could bring a column of its own to the board, but it could not
//! bring a field, and a person could not change what a task held without a new binary.
//!
//! Now the shape lives in the board's own database, in the `meta` table, and is read when
//! the board runs. A new board is made from [`seed`]; a board that already exists keeps the
//! shape it was made with, and its metadata is written the first time this version opens
//! it. A plugin that brings a field adds a column and says so in the metadata, and the
//! board reads it like any other.
//!
//! The tables at the core are still the board's own: a task is a task, and its columns
//! have their meanings. What is runtime is the list of them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::store::{self, Store};

/// The tables the board's shape is kept for.
pub const TASKS: &str = "tasks";
pub const PROJECTS: &str = "projects";
pub const COMMENTS: &str = "comments";

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnKind {
    /// Text.
    Text,
    /// A number.
    Number,
    /// True or false.
    Bool,
    /// Several values, separated by commas, like tags.
    List,
}

impl ColumnKind {
    /// The SQLite type the column is made of.
    #[allow(dead_code, reason = "used when a plugin brings a column")]
    pub fn sql(self) -> &'static str {
        match self {
            ColumnKind::Text => "TEXT",
            ColumnKind::Number => "REAL",
            ColumnKind::Bool => "INTEGER",
            ColumnKind::List => "TEXT",
        }
    }

    /// The type a column is made of when it is added to a table that already has it.
    ///
    /// A column of text is the safe one: SQLite takes any value in a text column, so a
    /// column that was added as text can hold anything, and one that was added as a
    /// number can only hold a number.
    #[allow(dead_code, reason = "used when a plugin brings a column")]
    pub fn added_sql(self) -> &'static str {
        match self {
            ColumnKind::Text | ColumnKind::List => "TEXT",
            ColumnKind::Number => "REAL",
            ColumnKind::Bool => "INTEGER",
        }
    }
}

/// One column of a table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Column {
    /// The column's name, as it is in the database and as the board shows it.
    pub name: String,
    /// What it holds.
    pub kind: ColumnKind,
    /// True when the column is one the board itself is built on.
    ///
    /// A core column has a meaning the board knows: a title is a title, and the board
    /// shows it in the task's line. A column that is not core is data, and the board
    /// shows it as it is.
    #[serde(default)]
    pub core: bool,
}

impl Column {
    /// A column of the board's own.
    pub fn core(name: &str, kind: ColumnKind) -> Self {
        Self { name: name.to_string(), kind, core: true }
    }

    /// A column that holds data.
    #[allow(dead_code, reason = "used when a plugin brings a column")]
    pub fn data(name: &str, kind: ColumnKind) -> Self {
        Self { name: name.to_string(), kind, core: false }
    }
}

/// One table of the board.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Table {
    /// The table's name, as it is in the database.
    pub name: String,
    /// Its columns, in the order they are read.
    pub columns: Vec<Column>,
}

impl Table {
    /// The table of the given name, if the shape has it.
    pub fn find<'a>(tables: &'a [Table], name: &str) -> Option<&'a Table> {
        tables.iter().find(|t| t.name == name)
    }
}

/// The shape a new board is made from.
///
/// This is the board's own columns: the ones it has always had. A board made before this
/// version is given the same shape, so the two are the same board as far as anything can
/// tell.
pub fn seed() -> Vec<Table> {
    vec![
        Table {
            name: TASKS.to_string(),
            columns: vec![
                Column::core("id", ColumnKind::Number),
                Column::core("project_id", ColumnKind::Number),
                Column::core("title", ColumnKind::Text),
                Column::core("description", ColumnKind::Text),
                Column::core("status", ColumnKind::Text),
                Column::core("position", ColumnKind::Number),
                Column::core("created_at", ColumnKind::Text),
                Column::core("updated_at", ColumnKind::Text),
                Column::core("tags", ColumnKind::List),
                Column::core("human", ColumnKind::Bool),
                Column::core("url", ColumnKind::Text),
                Column::core("escalated", ColumnKind::Bool),
                Column::core("priority", ColumnKind::Number),
                Column::core("taken_by", ColumnKind::Text),
            ],
        },
        Table {
            name: PROJECTS.to_string(),
            columns: vec![
                Column::core("id", ColumnKind::Number),
                Column::core("slug", ColumnKind::Text),
                Column::core("name", ColumnKind::Text),
                Column::core("repo", ColumnKind::Text),
                Column::core("created_at", ColumnKind::Text),
                Column::core("color", ColumnKind::Text),
                Column::core("position", ColumnKind::Number),
                Column::core("archived_at", ColumnKind::Text),
            ],
        },
        Table {
            name: COMMENTS.to_string(),
            columns: vec![
                Column::core("id", ColumnKind::Number),
                Column::core("task_id", ColumnKind::Number),
                Column::core("author", ColumnKind::Text),
                Column::core("body", ColumnKind::Text),
                Column::core("created_at", ColumnKind::Text),
            ],
        },
    ]
}

/// The tables at the core, as they are made when a board is new.
///
/// The board's own tables, with their indexes. The change counter and the events are not
/// here: the counter is kept by the host now, and the events have their own migrations,
/// because a board that already has them must keep them.
const DDL: &str = "
CREATE TABLE IF NOT EXISTS projects (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    slug       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    repo       TEXT UNIQUE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS tasks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL,
    position    REAL NOT NULL,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS tasks_by_column ON tasks(status, position);

-- The index a task's project is found by. It is replaced later by one that also holds the
-- column and the place in it, but it is made here first so the boards that were made
-- before that replacement have it too.
CREATE INDEX IF NOT EXISTS tasks_by_project ON tasks(project_id);

CREATE TABLE IF NOT EXISTS comments (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    author     TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS comments_by_task ON comments(task_id);

-- The change counter the board polls. The host keeps it now, in the same transaction as
-- the change, so a change made by an agent shows up on the board as it always did.
INSERT OR IGNORE INTO meta (key, value) VALUES ('changes', '0');
";

/// The key the shape of a table is kept under.
fn key(table: &str) -> String {
    format!("schema:{table}")
}

/// Makes the tables a new board is built from.
///
/// A board that already has them is left alone: the statements ask for what is there
/// first.
pub fn apply(conn: &rusqlite::Connection) -> store::Result<()> {
    conn.execute_batch(DDL).map_err(|e| store::Error::Invalid(format!("cannot make the board's tables: {e}")))?;
    Ok(())
}

/// The triggers that record what changed on the board.
///
/// They are made here, in one place, so a board cannot end up with two versions of the
/// same trigger. The trigger that watches a task's columns is made from the shape, so a
/// column that is added later joins the watch.
///
/// Every trigger copies who did the change into the event. A trigger cannot see who made a
/// change, so the host writes it into the task first, in the same write as the change.
pub fn events_triggers(conn: &rusqlite::Connection) -> store::Result<()> {
    let columns = core_names_of(conn, TASKS)?;
    // The board's own columns that mean something on their own. The others — the ids and
    // the times — change on their own, and would report a change that nobody made.
    let watched = ["title", "description", "tags", "url", "human", "project_id", "priority"];
    let watched: Vec<&str> = watched.iter().filter(|c| columns.iter().any(|n| n == *c)).copied().collect();
    let condition = watched.iter().map(|c| format!("old.{c} IS NOT new.{c}")).collect::<Vec<_>>().join(" OR ");
    let sql = format!(
        "DROP TRIGGER IF EXISTS events_task_created;
         CREATE TRIGGER events_task_created AFTER INSERT ON tasks BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_to, author)
             VALUES ('task.created', new.id, new.project_id, (SELECT slug FROM projects WHERE id = new.project_id), new.status, new.last_actor);
         END;
         DROP TRIGGER IF EXISTS events_task_moved;
         CREATE TRIGGER events_task_moved AFTER UPDATE OF status ON tasks WHEN old.status IS NOT new.status BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_from, status_to, author)
             VALUES ('task.moved', new.id, new.project_id, (SELECT slug FROM projects WHERE id = new.project_id),
                     old.status, new.status, new.last_actor);
         END;
         DROP TRIGGER IF EXISTS events_task_updated;
         CREATE TRIGGER events_task_updated AFTER UPDATE ON tasks
         WHEN old.status IS new.status AND ({condition}) BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_to, author)
             VALUES ('task.updated', new.id, new.project_id, (SELECT slug FROM projects WHERE id = new.project_id), new.status, new.last_actor);
         END;
         DROP TRIGGER IF EXISTS events_task_deleted;
         CREATE TRIGGER events_task_deleted AFTER DELETE ON tasks
         WHEN EXISTS (SELECT 1 FROM projects WHERE id = old.project_id) BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_from, author)
             VALUES ('task.deleted', old.id, old.project_id, (SELECT slug FROM projects WHERE id = old.project_id), old.status, old.last_actor);
         END;
         DROP TRIGGER IF EXISTS events_project_deleted;
         CREATE TRIGGER events_project_deleted BEFORE DELETE ON projects BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_from, author)
             SELECT 'task.deleted', t.id, t.project_id, old.slug, t.status, t.last_actor
             FROM tasks t WHERE t.project_id = old.id ORDER BY t.id;
         END;
         DROP TRIGGER IF EXISTS events_blocker_deleted;
         CREATE TRIGGER events_blocker_deleted AFTER DELETE ON task_waits
         WHEN NOT EXISTS (SELECT 1 FROM tasks WHERE id = old.waits_on_id) BEGIN
             INSERT INTO events (kind, task_id, project_id, project, status_to, author)
             SELECT 'task.updated', t.id, t.project_id, p.slug, t.status, t.last_actor
             FROM tasks t JOIN projects p ON p.id = t.project_id WHERE t.id = old.task_id;
         END;"
    );
    conn.execute_batch(&sql)
        .map_err(|e| store::Error::Invalid(format!("cannot make the board's record of changes: {e}")))
}

/// The shape the board has, as it is written down.
///
/// A board that has no shape written yet — one made before this version — is given the
/// shape it was made with. The tables are already there; only the record of them is
/// missing, so nothing is changed in the data.
pub fn load(store: &Store) -> store::Result<Vec<Table>> {
    let tables = read(store)?;
    if !tables.is_empty() {
        return Ok(tables);
    }
    let seed = seed();
    write(store, &seed)?;
    Ok(seed)
}

/// The shape the board has, written down on a connection the caller holds.
///
/// A board that has no shape yet is given the shape it was made with, and the record of it
/// is written on the same connection, so it lands with the change that made the board.
pub fn load_in(conn: &rusqlite::Connection) -> store::Result<Vec<Table>> {
    let mut tables = Vec::new();
    for name in [TASKS, PROJECTS, COMMENTS] {
        let Some(text) = meta_in(conn, &key(name))? else { continue };
        let table: Table = serde_json::from_str(&text)
            .map_err(|e| store::Error::Invalid(format!("the board's shape for {name} cannot be read: {e}")))?;
        tables.push(table);
    }
    if !tables.is_empty() {
        return Ok(tables);
    }
    let seed = seed();
    for table in &seed {
        write_in(conn, table)?;
    }
    Ok(seed)
}

/// The names of the columns that are the board's own, read on a connection the caller holds.
pub fn core_names_of(conn: &rusqlite::Connection, table: &str) -> store::Result<Vec<String>> {
    let Some(text) = meta_in(conn, &key(table))? else { return Ok(Vec::new()) };
    let table: Table = serde_json::from_str(&text)
        .map_err(|e| store::Error::Invalid(format!("the board's shape for {table} cannot be read: {e}")))?;
    Ok(table.columns.into_iter().filter(|c| c.core).map(|c| c.name).collect())
}

/// A value the board keeps, read on a connection the caller holds.
fn meta_in(conn: &rusqlite::Connection, key: &str) -> store::Result<Option<String>> {
    use rusqlite::OptionalExtension;
    Ok(conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional()?)
}

/// The shape the board has, written down.
pub fn write(store: &Store, tables: &[Table]) -> store::Result<()> {
    for table in tables {
        write_in(store.conn(), table)?;
    }
    Ok(())
}

/// Writes down the shape of one table, on a connection the caller holds.
pub fn write_in(conn: &rusqlite::Connection, table: &Table) -> store::Result<()> {
    let text =
        serde_json::to_string(table).map_err(|e| store::Error::Invalid(format!("cannot write the shape: {e}")))?;
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key(&table.name), text],
    )?;
    Ok(())
}

/// The shape the board has, as it is written down, without writing one if there is none.
fn read(store: &Store) -> store::Result<Vec<Table>> {
    let mut tables = Vec::new();
    for name in [TASKS, PROJECTS, COMMENTS] {
        let Some(text) = store.meta(&key(name))? else { continue };
        let table: Table = serde_json::from_str(&text)
            .map_err(|e| store::Error::Invalid(format!("the board's shape for {name} cannot be read: {e}")))?;
        tables.push(table);
    }
    Ok(tables)
}

/// The columns of a table, as the board has them.
pub fn columns(store: &Store, table: &str) -> store::Result<Vec<Column>> {
    let tables = load(store)?;
    Ok(Table::find(&tables, table).map(|t| t.columns.clone()).unwrap_or_default())
}

/// The columns of a table that are the board's own.
#[allow(dead_code, reason = "used when a plugin brings a column")]
pub fn core_columns(store: &Store, table: &str) -> store::Result<Vec<Column>> {
    Ok(columns(store, table)?.into_iter().filter(|c| c.core).collect())
}

/// The columns of a table that hold data rather than the board's own meaning.
#[allow(dead_code, reason = "used when a plugin brings a column")]
pub fn data_columns(store: &Store, table: &str) -> store::Result<Vec<Column>> {
    Ok(columns(store, table)?.into_iter().filter(|c| !c.core).collect())
}

/// The names of the columns that hold data, so a query can add them.
#[allow(dead_code, reason = "used when a plugin brings a column")]
pub fn data_names(store: &Store, table: &str) -> store::Result<Vec<String>> {
    Ok(data_columns(store, table)?.into_iter().map(|c| c.name).collect())
}

/// Adds a column to a table and writes down that it is there.
///
/// The column is added to the database and to the shape. A column that is already there
/// is left alone: a plugin that is installed again does not fail over it.
#[allow(dead_code, reason = "used when a plugin brings a column")]
pub fn add_column(store: &Store, table: &str, column: &Column) -> store::Result<()> {
    let mut tables = load(store)?;
    let Some(index) = tables.iter().position(|t| t.name == table) else {
        return Err(store::Error::Invalid(format!("the board has no {table} table")));
    };
    if tables[index].columns.iter().any(|c| c.name == column.name) {
        return Ok(());
    }
    // The name is checked here, not only where the SQL is built, because the name goes
    // into SQL as it is.
    if !column.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || column.name.is_empty() {
        return Err(store::Error::Invalid(format!("{:?} is not a column's name", column.name)));
    }
    store.alter_add_column(table, &column.name, column.kind.added_sql())?;
    tables[index].columns.push(column.clone());
    write(store, &tables)?;
    Ok(())
}

/// A field the board has: a column that holds data rather than the board's own meaning.
#[derive(Debug, Clone, Serialize)]
pub struct Field {
    /// The column's name, as the board keeps it.
    pub name: String,
    /// What it holds.
    pub kind: ColumnKind,
    /// The name the board shows, when it is different from the column's own.
    ///
    /// A field a plugin brings is shown under the name the plugin gave it, without the
    /// plugin's own mark, so the board reads as it always did.
    pub label: String,
}

/// The fields the board has, as the board shows them.
pub fn fields(store: &Store) -> store::Result<Vec<Field>> {
    let mut out = Vec::new();
    for column in data_columns(store, TASKS)? {
        let label = match column.name.split_once('_') {
            // The plugin's name is the first part, so the field is shown under the name the
            // plugin gave it.
            Some((_, rest)) if !rest.is_empty() => rest.to_string(),
            _ => column.name.clone(),
        };
        out.push(Field { name: column.name.clone(), kind: column.kind, label });
    }
    Ok(out)
}

/// The shape of the board, as the board shows it: the tables and their columns.
#[derive(Debug, Clone, Serialize)]
#[allow(dead_code, reason = "the board's page shows the shape, with the fields")]
pub struct Shape {
    /// Each table and its columns.
    pub tables: BTreeMap<String, Vec<Column>>,
}

/// The shape of the board, for the board's page and for agents.
#[allow(dead_code, reason = "the board's page shows the shape, with the fields")]
pub fn shape(store: &Store) -> store::Result<Shape> {
    let tables = load(store)?;
    let mut out = BTreeMap::new();
    for table in tables {
        out.insert(table.name, table.columns);
    }
    Ok(Shape { tables: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board with a store, for the tests that need one.
    fn store() -> (tempfile::TempDir, Store) {
        let tmp = tempfile::tempdir().unwrap();
        let home = crate::home::Home::open(tmp.path().join("home").to_path_buf()).unwrap();
        home.store().unwrap().migrate().unwrap();
        let store = home.store().unwrap();
        (tmp, store)
    }

    #[test]
    fn a_new_board_has_the_shape_the_seed_gives() {
        let (_tmp, store) = store();
        let tables = load(&store).unwrap();
        assert_eq!(tables.len(), 3);
        let tasks = Table::find(&tables, TASKS).unwrap();
        assert!(tasks.columns.iter().any(|c| c.name == "title" && c.core));
        assert!(tasks.columns.iter().any(|c| c.name == "status" && c.core));
    }

    /// The shape is written down, so the second read finds it rather than seeding again.
    #[test]
    fn the_shape_is_written_down_and_read_back() {
        let (_tmp, store) = store();
        load(&store).unwrap();
        let text = store.meta(&key(TASKS)).unwrap().unwrap();
        assert!(text.contains("\"title\""), "{text}");
        let again = load(&store).unwrap();
        assert_eq!(again, seed());
    }

    /// A column that is added is in the database and in the shape.
    #[test]
    fn an_added_column_is_in_the_database_and_in_the_shape() {
        let (_tmp, store) = store();
        add_column(&store, TASKS, &Column::data("customer_id", ColumnKind::Text)).unwrap();
        // The column is there.
        let names: Vec<String> = store
            .conn()
            .prepare("PRAGMA table_info(tasks)")
            .unwrap()
            .query_map([], |r| r.get(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(names.contains(&"customer_id".to_string()), "{names:?}");
        // And the shape knows it.
        let columns = columns(&store, TASKS).unwrap();
        assert!(columns.iter().any(|c| c.name == "customer_id" && !c.core));
    }

    /// Adding the same column twice is not an error: a plugin installed again does not fail.
    #[test]
    fn the_same_column_added_twice_is_left_alone() {
        let (_tmp, store) = store();
        add_column(&store, TASKS, &Column::data("customer_id", ColumnKind::Text)).unwrap();
        add_column(&store, TASKS, &Column::data("customer_id", ColumnKind::Text)).unwrap();
        let columns = columns(&store, TASKS).unwrap();
        assert_eq!(columns.iter().filter(|c| c.name == "customer_id").count(), 1);
    }

    /// A column's name goes into SQL as it is, so it has to be a plain one.
    #[test]
    fn a_column_needs_a_plain_name() {
        let (_tmp, store) = store();
        let err = add_column(&store, TASKS, &Column::data("bad name; DROP TABLE tasks", ColumnKind::Text))
            .unwrap_err()
            .to_string();
        assert!(err.contains("not a column's name"), "{err}");
    }

    /// A column of a table the board does not have is refused.
    #[test]
    fn a_column_of_a_table_that_is_not_there_is_refused() {
        let (_tmp, store) = store();
        let err = add_column(&store, "nope", &Column::data("x", ColumnKind::Text)).unwrap_err().to_string();
        assert!(err.contains("no nope table"), "{err}");
    }
}
