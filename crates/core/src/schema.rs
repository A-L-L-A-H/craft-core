//! Collection and field definitions.
//!
//! A [`Collection`] is the runtime description of a table. The registry turns
//! these into DDL at boot and the generic CRUD layer reads them at request time,
//! so adding a domain concept is a data change, not a codegen step.

use sea_query::{Alias, ColumnDef, ColumnType, ForeignKeyAction, Index, Table};

/// The storage type of a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    /// UTF-8 text. Also used for UUIDs so SQLite and Postgres behave identically.
    Text,
    /// 64-bit integer.
    Int,
    /// 64-bit float.
    Float,
    /// Boolean.
    Bool,
    /// Timestamp without timezone, stored as UTC.
    DateTime,
    /// Arbitrary JSON document.
    Json,
    /// Reference to another collection by id.
    Ref(String),
}

impl FieldKind {
    /// The `sea_query` column type for this kind.
    ///
    /// `Text` is used for UUIDs on purpose: Postgres' native `uuid` type would
    /// require UUID-typed bind parameters, which breaks the shared SQLite code
    /// path. Storing them as text keeps both engines byte-compatible.
    #[must_use]
    pub const fn column_type(&self) -> ColumnType {
        match self {
            Self::Text => ColumnType::Text,
            Self::Int => ColumnType::BigInteger,
            Self::Float => ColumnType::Double,
            Self::Bool => ColumnType::Boolean,
            Self::DateTime => ColumnType::Timestamp,
            Self::Json => ColumnType::Json,
            Self::Ref(_) => ColumnType::BigInteger,
        }
    }

    /// The name used in the schema API, e.g. `text` or `ref:tasks`.
    #[must_use]
    pub fn kind_name(&self) -> String {
        match self {
            Self::Text => "text".into(),
            Self::Int => "int".into(),
            Self::Float => "float".into(),
            Self::Bool => "bool".into(),
            Self::DateTime => "datetime".into(),
            Self::Json => "json".into(),
            Self::Ref(target) => format!("ref:{target}"),
        }
    }
}

/// A value used when a field is not supplied on create.
#[derive(Debug, Clone, PartialEq)]
pub enum DefaultVal {
    Text(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Json(serde_json::Value),
}

impl DefaultVal {
    /// The JSON representation used by the schema API.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Self::Text(v) => serde_json::Value::String(v.clone()),
            Self::Int(v) => serde_json::Value::from(*v),
            Self::Float(v) => serde_json::Value::from(*v),
            Self::Bool(v) => serde_json::Value::from(*v),
            Self::Json(v) => v.clone(),
        }
    }
}

/// A single column on a collection.
#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub kind: FieldKind,
    pub required: bool,
    pub unique: bool,
    pub default: Option<DefaultVal>,
}

impl Field {
    pub fn new(name: impl Into<String>, kind: FieldKind, required: bool) -> Self {
        Self {
            name: name.into(),
            kind,
            required,
            unique: false,
            default: None,
        }
    }

    #[must_use]
    pub const fn unique(mut self) -> Self {
        self.unique = true;
        self
    }

    #[must_use]
    pub fn with_default(mut self, value: DefaultVal) -> Self {
        self.default = Some(value);
        self
    }

    /// Whether the field points at another collection.
    #[must_use]
    pub fn reference(&self) -> Option<&str> {
        match &self.kind {
            FieldKind::Ref(target) => Some(target.as_str()),
            _ => None,
        }
    }
}

/// Who may read a collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Any authenticated user may read it.
    Public,
    /// Only members of the owning tenant may read it.
    Tenant,
}

/// The runtime description of a table.
#[derive(Debug, Clone)]
pub struct Collection {
    pub name: String,
    pub table: String,
    pub fields: Vec<Field>,
    pub visibility: Visibility,
    /// Whether writes are restricted to the tenant owning the row.
    pub tenant_scoped: bool,
    /// Whether reads are additionally restricted to a single team.
    pub team_scoped: bool,
}

impl Collection {
    pub fn new(name: impl Into<String>, table: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            table: table.into(),
            fields: Vec::new(),
            visibility: Visibility::Tenant,
            tenant_scoped: true,
            team_scoped: false,
        }
    }

    /// Add a column.
    #[must_use]
    pub fn field(mut self, name: impl Into<String>, kind: FieldKind, required: bool) -> Self {
        self.fields.push(Field::new(name, kind, required));
        self
    }

    /// Add a uniquely indexed column.
    #[must_use]
    pub fn unique_field(
        mut self,
        name: impl Into<String>,
        kind: FieldKind,
        required: bool,
    ) -> Self {
        self.fields.push(Field::new(name, kind, required).unique());
        self
    }

    /// Set the default used when the field is omitted on create.
    #[must_use]
    pub fn default(mut self, name: &str, value: DefaultVal) -> Self {
        if let Some(field) = self.fields.iter_mut().find(|f| f.name == name) {
            field.default = Some(value);
        }
        self
    }

    /// Mark the collection as readable by any authenticated user.
    #[must_use]
    pub const fn public(mut self) -> Self {
        self.visibility = Visibility::Public;
        self.tenant_scoped = false;
        self
    }

    /// Mark the collection as owned by a tenant.
    #[must_use]
    pub const fn tenant_scoped(mut self) -> Self {
        self.tenant_scoped = true;
        self.visibility = Visibility::Tenant;
        self
    }

    /// Additionally restrict reads to a single team.
    #[must_use]
    pub const fn team_scoped(mut self) -> Self {
        self.team_scoped = true;
        self
    }

    /// Look up a field by name.
    #[must_use]
    pub fn field_by_name(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    /// The type of a column.
    ///
    /// The `id` column is not a declared field but every collection has one,
    /// and it is an integer. The timestamp columns are text in practice, so
    /// they are treated as such.
    #[must_use]
    pub fn column_kind(&self, name: &str) -> FieldKind {
        match name {
            ID_COLUMN => FieldKind::Int,
            CREATED_AT_COLUMN | UPDATED_AT_COLUMN => FieldKind::DateTime,
            _ => self
                .field_by_name(name)
                .map_or(FieldKind::Text, |f| f.kind.clone()),
        }
    }

    /// Whether the named column belongs to this collection.
    #[must_use]
    pub fn has_column(&self, name: &str) -> bool {
        name == ID_COLUMN
            || name == CREATED_AT_COLUMN
            || name == UPDATED_AT_COLUMN
            || self.field_by_name(name).is_some()
    }

    /// Build the `CREATE TABLE IF NOT EXISTS` statement for this collection.
    #[must_use]
    pub fn create_table_statement(&self) -> sea_query::TableCreateStatement {
        let mut stmt = Table::create();
        stmt.table(Alias::new(&self.table));
        stmt.if_not_exists();
        stmt.col(
            ColumnDef::new(ID_COLUMN)
                .big_integer()
                .not_null()
                .auto_increment()
                .primary_key(),
        );
        stmt.col(
            ColumnDef::new(CREATED_AT_COLUMN)
                .timestamp()
                .not_null()
                .default(sea_query::Expr::current_timestamp()),
        );
        stmt.col(
            ColumnDef::new(UPDATED_AT_COLUMN)
                .timestamp()
                .not_null()
                .default(sea_query::Expr::current_timestamp()),
        );

        for field in &self.fields {
            let mut col =
                ColumnDef::new_with_type(Alias::new(&field.name), field.kind.column_type());
            if field.required {
                col.not_null();
            }
            stmt.col(col);
        }

        // The primary key is declared on the `id` column itself, so no separate
        // `PRIMARY KEY` constraint is added here.
        for field in self.fields.iter().filter(|f| f.unique) {
            let mut index = Index::create();
            index.name(format!("{}_{}_unique", self.table, field.name));
            index.col(Alias::new(&field.name));
            index.unique();
            stmt.index(&mut index);
        }

        // Foreign keys are declared inline: SQLite cannot add a constraint to
        // an existing table, so it has to be part of the `CREATE TABLE`.
        //
        // They are not cascaded: the product deletes children explicitly, which
        // keeps SQLite and Postgres behaviour equal.
        //
        // The registry is sorted so that a table is created after the ones it
        // references; see `Registry::creation_order`.
        for field in &self.fields {
            if let Some(target) = field.reference() {
                stmt.foreign_key(
                    sea_query::ForeignKey::create()
                        .name(format!("{}_{}_fk", self.table, field.name))
                        .from_tbl(Alias::new(&self.table))
                        .from_col(Alias::new(&field.name))
                        .to_tbl(Alias::new(target))
                        .to_col(Alias::new(ID_COLUMN))
                        .on_delete(ForeignKeyAction::Restrict)
                        .on_update(ForeignKeyAction::Cascade),
                );
            }
        }

        stmt
    }

    /// A serialisable view of the collection, used by `GET /api/schema` to drive
    /// the frontend's dynamic forms and tables.
    #[must_use]
    pub fn view(&self) -> CollectionView {
        CollectionView {
            name: self.name.clone(),
            table: self.table.clone(),
            visibility: match self.visibility {
                Visibility::Public => "public",
                Visibility::Tenant => "tenant",
            },
            tenant_scoped: self.tenant_scoped,
            team_scoped: self.team_scoped,
            fields: self
                .fields
                .iter()
                .map(|f| FieldView {
                    name: f.name.clone(),
                    kind: f.kind.kind_name(),
                    required: f.required,
                    unique: f.unique,
                    default: f.default.as_ref().map(DefaultVal::to_json),
                    reference: f.reference().map(str::to_owned),
                })
                .collect(),
        }
    }
}

/// The primary key column added to every collection.
pub const ID_COLUMN: &str = "id";
/// Creation timestamp added to every collection.
pub const CREATED_AT_COLUMN: &str = "created_at";
/// Update timestamp added to every collection.
pub const UPDATED_AT_COLUMN: &str = "updated_at";

/// A serialisable view of a collection.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CollectionView {
    pub name: String,
    pub table: String,
    pub visibility: &'static str,
    pub tenant_scoped: bool,
    pub team_scoped: bool,
    pub fields: Vec<FieldView>,
}

/// A serialisable view of a field.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FieldView {
    pub name: String,
    pub kind: String,
    pub required: bool,
    pub unique: bool,
    pub default: Option<serde_json::Value>,
    pub reference: Option<String>,
}
