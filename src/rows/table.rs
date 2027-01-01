//! The queries for the rows of one entity.

use std::{marker::PhantomData, sync::Arc};

use unidatabase::{
    Backend, Deletable, Dialect, Driver, DynamicRow, Insertable, Searchable, SqlTarget, Updatable,
};
use uniquery::{Delete, Expr, Insert, Select, Update as UpdateQuery, col};

use super::{
    Cipher, Entity, FieldOf, FieldValue, Filter, RowError, RowReader, RowWriter, Unencrypted,
    row::{
        PlainValue, Purpose, RowCipher, Values, additional_values, complete_additional, find_field,
        id_text, now,
    },
};
use crate::{AdditionalFields, EntityDef, Schema, SchemaError};

// -------------------- Table --------------------

/// Reads and writes the rows of `E`, under the names that a schema has.
///
/// Create it once, when the application starts. Clones are cheap.
///
/// See the [module](crate::rows) for an example.
pub struct Table<E> {
    entity: Arc<EntityDef>,
    cipher: Option<Arc<dyn Cipher>>,
    /// The columns that a row is read from, with the table in front.
    columns: Arc<[String]>,
    /// Selects them.
    select: Arc<Select>,
    rows: PhantomData<fn() -> E>,
}

impl<E> Clone for Table<E> {
    fn clone(&self) -> Self {
        Self {
            entity: Arc::clone(&self.entity),
            cipher: self.cipher.clone(),
            columns: Arc::clone(&self.columns),
            select: Arc::clone(&self.select),
            rows: PhantomData,
        }
    }
}

impl<E: Entity> Table<E> {
    // ----- Construction

    /// Creates a table for an entity without encrypted fields.
    ///
    /// Another one does not compile:
    ///
    /// ```compile_fail,E0277
    /// use unischema::{Schema, rows::{Entity, Table}};
    ///
    /// #[derive(Entity)]
    /// struct Secret {
    ///     #[field(id)]
    ///     id: String,
    ///     #[field(encrypted)]
    ///     value: String,
    /// }
    ///
    /// Table::<Secret>::new(&Schema::new());
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if `schema` does not have the entity, or one of its fields.
    pub fn new(schema: &Schema) -> Result<Self, SchemaError>
    where
        E: Unencrypted,
    {
        Self::build(schema, None)
    }

    /// Creates a table whose encrypted fields go through `cipher`.
    ///
    /// # Errors
    ///
    /// As [`new`](Self::new).
    pub fn with_cipher(schema: &Schema, cipher: impl Cipher) -> Result<Self, SchemaError> {
        Self::build(schema, Some(Arc::new(cipher)))
    }

    fn build(schema: &Schema, cipher: Option<Arc<dyn Cipher>>) -> Result<Self, SchemaError> {
        let entity = schema.require_entity(E::NAME)?;
        let table = entity.table_name();

        // ----- Prepare the Query That Most Methods Start With
        let mut columns = Vec::new();
        for field in E::FIELDS {
            columns.push(find_field(entity, field)?.column_name());
        }
        for field in entity.additional_fields() {
            columns.push(field.column_name());
        }
        let columns: Arc<[String]> = columns
            .into_iter()
            .map(|column| format!("{table}.{column}"))
            .collect();
        let select = columns.iter().fold(Select::from(table), |query, column| {
            query.select(column.as_str())
        });

        Ok(Self {
            entity: Arc::new(entity.clone()),
            cipher,
            columns,
            select: Arc::new(select),
            rows: PhantomData,
        })
    }

    // ----- Names

    /// Returns the description of the table, with its name.
    pub fn entity(&self) -> &EntityDef {
        &self.entity
    }

    /// Returns the column of a field, for queries that are written by hand.
    pub fn column(&self, field: impl FieldOf<E>) -> &str {
        self.entity
            .column_name(field.name())
            .expect("every field was looked up when the table was created")
    }

    /// The column with its table, so that it is also clear in a join.
    fn qualified(&self, name: &str) -> String {
        let column = self
            .entity
            .column_name(name)
            .expect("every field was looked up when the table was created");

        format!("{}.{column}", self.entity.table_name())
    }

    // -------------------- Reading --------------------

    /// Finds the rows that match, in any order.
    ///
    /// # Errors
    ///
    /// Fails if the query fails, or a row cannot be read.
    pub async fn find<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        filter: Filter<E>,
    ) -> Result<Vec<E>, RowError> {
        self.fetch(db, self.select_where(filter)).await
    }

    /// Finds a row that matches. If there are several, it can be any of them.
    ///
    /// # Errors
    ///
    /// As [`find`](Self::find).
    pub async fn find_one<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        filter: Filter<E>,
    ) -> Result<Option<E>, RowError> {
        let query = self.select_where(filter).limit(1);

        Ok(self.fetch(db, query).await?.pop())
    }

    /// Like [`find`](Self::find), and locks the rows until the transaction `tx`
    /// ends.
    ///
    /// SQLite has no row locks and needs none: a transaction of Unidatabase
    /// keeps every other one from writing.
    ///
    /// # Errors
    ///
    /// As [`find`](Self::find).
    pub async fn lock<D: Driver<Target: SqlTarget>>(
        &self,
        tx: &mut D,
        filter: Filter<E>,
    ) -> Result<Vec<E>, RowError> {
        let query = self.select_where(filter);
        let query = match <D as Backend>::DIALECT {
            Dialect::Sqlite => query,
            _ => query.for_update(),
        };

        self.fetch(tx, query).await
    }

    /// Starts a Uniquery `Select` of every column that [`fetch`](Self::fetch)
    /// needs, for orders, limits, joins and other conditions.
    ///
    /// ```ignore
    /// let latest = notes
    ///     .select()
    ///     .order_by(col(notes.column(Note::CREATED_AT)).desc())
    ///     .limit(10);
    /// let latest = notes.fetch(&mut db, latest).await?;
    /// ```
    pub fn select(&self) -> Select {
        Select::clone(&self.select)
    }

    /// Returns the columns of [`select`](Self::select), with the table in front.
    ///
    /// Use them to read several tables at once, and take each row apart with
    /// [`split`](Self::split):
    ///
    /// ```ignore
    /// let query = authors
    ///     .columns()
    ///     .iter()
    ///     .fold(notes.select(), |query, column| query.select(column.as_str()))
    ///     .inner_join("authors", col("authors.id").eq(col("notes.author")));
    /// for row in query.execute(&mut db).await? {
    ///     let (note, row) = notes.split(row)?;
    ///     let (author, _) = authors.split(row)?;
    /// }
    /// ```
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// Reads a row from the first columns of a joined one, and returns the
    /// others.
    ///
    /// # Errors
    ///
    /// As [`read`](Self::read).
    pub fn split(&self, row: DynamicRow) -> Result<(E, DynamicRow), RowError> {
        let count = self.columns.len();
        let (columns, mut values) = row.into_parts();
        let count = count.min(values.len());
        let others = values.split_off(count);

        Ok((
            self.read(DynamicRow::from_shared(columns[..count].into(), values))?,
            DynamicRow::from_shared(columns[count..].into(), others),
        ))
    }

    fn select_where(&self, filter: Filter<E>) -> Select {
        self.select()
            .where_(filter.into_expr(&|name| self.qualified(name)))
    }

    /// Runs a query that [`select`](Self::select) started.
    ///
    /// # Errors
    ///
    /// As [`find`](Self::find).
    pub async fn fetch<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        query: Select,
    ) -> Result<Vec<E>, RowError> {
        let rows: Vec<DynamicRow> = query.execute(db).await?;

        rows.into_iter().map(|row| self.read(row)).collect()
    }

    /// Reads a row that has the columns of [`select`](Self::select).
    ///
    /// # Errors
    ///
    /// Fails if a column is missing, or has a value of another type.
    pub fn read(&self, row: DynamicRow) -> Result<E, RowError> {
        E::read(&mut RowReader::new::<E::Id>(
            row,
            &self.entity,
            self.cipher.as_deref(),
        )?)
    }

    // -------------------- Writing --------------------

    /// Adds a row.
    ///
    /// `row` becomes what is stored: with timestamps, and with the defaults and
    /// normalized values of additional fields.
    ///
    /// # Errors
    ///
    /// Fails with [`RowError::Conflict`] if a unique value is taken, and with
    /// [`RowError::Field`] if an additional field is missing or not valid.
    pub async fn insert<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        row: &mut E,
    ) -> Result<(), RowError> {
        let (columns, values): (Vec<_>, Vec<_>) =
            self.values(row, Purpose::Insert)?.into_iter().unzip();
        let query = Insert::into(self.entity.table_name())
            .columns(columns)
            .values(values);

        self.finish(query.execute(db).await).map(drop)
    }

    /// Checks the additional fields of a new row, as [`insert`](Self::insert)
    /// does, and completes them with their defaults.
    ///
    /// # Errors
    ///
    /// Fails with [`RowError::Field`] if one is missing or not valid.
    pub fn check_additional(&self, fields: &mut AdditionalFields) -> Result<(), RowError> {
        complete_additional(&self.entity, fields)?;

        additional_values(&self.entity, fields).map(drop)
    }

    /// Writes every field of a row that exists, and returns whether it does.
    ///
    /// This overwrites changes that others made since the row was read, so
    /// [lock](Self::lock) it first.
    ///
    /// Every additional field is checked again. If the row may be older than the
    /// current rules, use [`save_changes`](Self::save_changes).
    ///
    /// # Errors
    ///
    /// As [`insert`](Self::insert).
    pub async fn save<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        row: &mut E,
    ) -> Result<bool, RowError> {
        let id = id_text(row.id());
        let values = self.values(row, Purpose::Save)?;

        self.write(db, values, &id).await
    }

    /// Like [`save`](Self::save), but only writes and checks the fields that
    /// differ from `before`, the row as it was read. The field `updated_at` is
    /// always written.
    ///
    /// ```ignore
    /// let before = note.clone();
    /// note.title = "New".to_owned();
    /// notes.save_changes(tx, before, &mut note).await?;
    /// ```
    ///
    /// # Errors
    ///
    /// As [`insert`](Self::insert).
    pub async fn save_changes<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        mut before: E,
        row: &mut E,
    ) -> Result<bool, RowError> {
        // ----- Read the Old Values
        let id = id_text(before.id());
        let mut old = RowWriter::new(&self.entity, Purpose::Compare);
        before.write(&mut old)?;

        // ----- Keep What Differs
        let old_fields = old.additional_fields.unwrap_or_default();
        let mut new = RowWriter::new(&self.entity, Purpose::Change(&old_fields));
        row.write(&mut new)?;
        new.values.retain(|value| !old.values.contains(value));
        let values = self.finish_values(new, id.clone())?;

        // ----- Write
        if values.is_empty() {
            let filter = Filter::<E>::equal(E::ID, before.id());
            return Ok(self.find_one(db, filter).await?.is_some());
        }
        self.write(db, values, &id).await
    }

    async fn write<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        values: Values,
        id: &str,
    ) -> Result<bool, RowError> {
        let query = self.update_query(values).where_(self.has_id(id));

        Ok(self.finish(query.execute(db).await)?.rows_affected > 0)
    }

    /// Starts to change single fields of the row with this ID.
    ///
    /// The value has to have the type of the field:
    ///
    /// ```compile_fail,E0277
    /// # use unischema::{Schema, rows::{Entity, Table}};
    /// # #[derive(Entity)]
    /// # struct Note {
    /// #     #[field(id)]
    /// #     id: String,
    /// #     done: bool,
    /// # }
    /// # fn example(notes: Table<Note>) {
    /// notes.update("1").set(Note::DONE, "yes");
    /// # }
    /// ```
    pub fn update(&self, id: impl Into<E::Id>) -> Update<'_, E> {
        Update {
            table: self,
            id: Some(id_text(&id.into())),
            values: Values::new(),
            condition: None,
            error: None,
        }
    }

    /// Like [`update`](Self::update), for every row that matches.
    ///
    /// Encrypted fields cannot be set, because each value belongs to one row.
    pub fn update_where(&self, filter: Filter<E>) -> Update<'_, E> {
        Update {
            table: self,
            id: None,
            values: Values::new(),
            condition: Some(filter),
            error: None,
        }
    }

    /// Deletes the rows that match, and returns how many there were.
    ///
    /// # Errors
    ///
    /// Fails with [`RowError::Reference`] if a row is still referenced.
    pub async fn delete<D: Driver<Target: SqlTarget>>(
        &self,
        db: &mut D,
        filter: Filter<E>,
    ) -> Result<u64, RowError> {
        let query = Delete::from(self.entity.table_name())
            .where_(filter.into_expr(&|name| self.qualified(name)));

        Ok(self.finish(query.execute(db).await)?.rows_affected)
    }

    // -------------------- Statements --------------------

    /// Collects the values of a row, and updates it to what is stored.
    fn values(&self, row: &mut E, purpose: Purpose<'_>) -> Result<Values, RowError> {
        let is_new = matches!(purpose, Purpose::Insert);
        let mut writer = RowWriter::new(&self.entity, purpose);
        row.write(&mut writer)?;
        if is_new && writer.additional_fields.is_none() {
            // The struct cannot say what the fields of others should be.
            writer.additional(&mut AdditionalFields::new())?;
        }

        self.finish_values(writer, id_text(row.id()))
    }

    /// Encrypts the values that need it, and looks up the columns.
    fn finish_values(&self, writer: RowWriter<'_>, row_id: String) -> Result<Values, RowError> {
        let cipher = self.row_cipher(row_id);
        let mut values = Values::with_capacity(writer.values.len());
        for PlainValue {
            name,
            value,
            is_encrypted,
        } in writer.values
        {
            let value = if is_encrypted {
                cipher.encrypt(&name, value)?
            } else {
                value
            };
            let column = find_field(&self.entity, &name)?.column_name();
            values.push((column.to_owned(), value));
        }
        values.extend(writer.additional_values);

        Ok(values)
    }

    fn row_cipher(&self, row_id: String) -> RowCipher<'_> {
        RowCipher {
            cipher: self.cipher.as_deref(),
            entity: &self.entity,
            row_id,
        }
    }

    fn update_query(&self, values: Values) -> UpdateQuery {
        values.into_iter().fold(
            UpdateQuery::table(self.entity.table_name()),
            |query, (column, value)| query.set(column, value),
        )
    }

    fn has_id(&self, id: &str) -> Expr {
        col(self.qualified(E::ID)).eq(id)
    }

    /// Names the field in a conflict.
    fn finish<T, F>(&self, result: Result<T, F>) -> Result<T, RowError>
    where
        RowError: From<F>,
    {
        result.map_err(|error| RowError::from(error).name_field(&self.entity))
    }
}

// -------------------- Update --------------------

/// Changes to one row, from [`Table::update`], or to several, from
/// [`Table::update_where`]. Nothing happens until
/// [`execute`](Self::execute).
#[must_use = "an update does nothing until it is executed"]
pub struct Update<'a, E> {
    table: &'a Table<E>,
    id: Option<String>,
    values: Values,
    condition: Option<Filter<E>>,
    /// The first error, which `execute` returns.
    error: Option<RowError>,
}

impl<E: Entity> Update<'_, E> {
    /// Sets a field.
    pub fn set<F: FieldOf<E>>(mut self, field: F, value: impl Into<F::Value>) -> Self {
        let value = value.into().to_sql();
        let value = match &self.id {
            _ if !F::IS_ENCRYPTED => Ok(value),
            Some(id) => {
                let cipher = self.table.row_cipher(id.clone());
                cipher.encrypt(field.name(), value)
            }
            None => Err(RowError::Cipher {
                field: field.name().to_owned(),
                source: "an encrypted value belongs to a single row".into(),
            }),
        };

        match value {
            Ok(value) => {
                let column = self.table.column(field).to_owned();
                self.values.push((column, value));
            }
            Err(error) => {
                self.error.get_or_insert(error);
            }
        }
        self
    }

    /// Sets additional fields, and leaves the others as they are.
    pub fn additional(mut self, mut fields: AdditionalFields) -> Self {
        match additional_values(&self.table.entity, &mut fields) {
            Ok(values) => self.values.extend(values),
            Err(error) => {
                self.error.get_or_insert(error);
            }
        }
        self
    }

    /// Only changes rows that also match `filter`.
    pub fn only_if(mut self, filter: Filter<E>) -> Self {
        self.condition = Some(match self.condition.take() {
            Some(condition) => condition.and(filter),
            None => filter,
        });
        self
    }

    /// Writes the changes, and returns whether there was a row to change.
    ///
    /// The field `updated_at` is set too. If nothing else is, no query runs, and
    /// the result is `false`.
    ///
    /// # Errors
    ///
    /// As [`Table::insert`].
    pub async fn execute<D: Driver<Target: SqlTarget>>(self, db: &mut D) -> Result<bool, RowError> {
        if let Some(error) = self.error {
            return Err(error);
        }
        if self.values.is_empty() {
            return Ok(false);
        }

        // ----- Timestamp
        let table = self.table;
        let mut values = self.values;
        if let Some(name) = E::UPDATED_AT {
            let column = find_field(&table.entity, name)?.column_name();
            if !values.iter().any(|(existing, _)| existing == column) {
                values.push((column.to_owned(), now().to_sql()));
            }
        }

        // ----- Execute
        let mut query = table.update_query(values);
        if let Some(id) = &self.id {
            query = query.where_(table.has_id(id));
        }
        if let Some(condition) = self.condition {
            query = query.where_(condition.into_expr(&|name| table.qualified(name)));
        }
        let result = table.finish(query.execute(db).await)?;

        Ok(result.rows_affected > 0)
    }
}
