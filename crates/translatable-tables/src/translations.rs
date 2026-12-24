use laravel::db::{self, Condition, Driver, Expr, IntoExpr, Values};
use laravel::model::{KeySource, Model, ModelKey};

use crate::columns::{TranslationColumns, key_of};
use crate::error::TranslatableError;
use crate::locale::Locale;
use crate::translatable::Translatable;

/// The attribute values to save for each locale, for
/// [`Translatable::save_translations`](crate::Translatable::save_translations).
///
/// The PHP package's `['es' => ['title' => 'Hola'], 'en' => ['title' => 'Hello']]` is:
///
/// ```ignore
/// Translations::new()
///     .set(&es, "title", "Hola")
///     .set(&en, "title", "Hello")
/// ```
///
/// Each value is bound as a query parameter. Setting an attribute twice for one locale keeps the
/// last value.
#[derive(Debug, Clone, Default)]
#[must_use = "translations do nothing until `save_translations` takes them"]
pub struct Translations {
    locales: Vec<LocaleValues>,
}

#[derive(Debug, Clone)]
struct LocaleValues {
    locale: Locale,
    attributes: Vec<(String, Expr)>,
}

impl Translations {
    /// No translations yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `attribute` to `value` in `locale`.
    pub fn set(
        mut self,
        locale: &Locale,
        attribute: impl Into<String>,
        value: impl IntoExpr,
    ) -> Self {
        let (attribute, value) = (attribute.into(), value.into_expr());
        match self
            .locales
            .iter_mut()
            .find(|entry| entry.locale == *locale)
        {
            Some(entry) => match entry
                .attributes
                .iter_mut()
                .find(|(name, _)| *name == attribute)
            {
                Some((_, existing)) => *existing = value,
                None => entry.attributes.push((attribute, value)),
            },
            None => self.locales.push(LocaleValues {
                locale: locale.clone(),
                attributes: vec![(attribute, value)],
            }),
        }
        self
    }

    /// Whether no attribute is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.locales.is_empty()
    }

    /// The locales with at least one attribute set, in the order they were first set.
    pub fn locales(&self) -> impl Iterator<Item = &Locale> {
        self.locales.iter().map(|entry| &entry.locale)
    }
}

struct LocaleRow {
    stored: Condition,
    changes: Values,
    row: Values,
    updates: Vec<&'static str>,
}

pub(crate) async fn save_translations<M: Translatable>(
    model: &M,
    translations: Translations,
) -> laravel::Result<()> {
    if translations.is_empty() {
        return Ok(());
    }
    let columns = TranslationColumns::of::<M>()?;
    let rows = locale_rows(model, &columns, translations)?;

    // The connection the reading methods query: the translation model's own, or else the one the
    // model was read from. The framework has no documented way to ask a model for it.
    let connection = match M::Translation::META
        .connection
        .or_else(|| model.__connection().name())
    {
        Some(name) => db::connection(name)?,
        None => db::default_connection()?,
    };
    connection
        .transaction(async |_| {
            for locale_row in rows {
                let stored = connection.table(columns.table()).filter(locale_row.stored);
                // An upsert alone can't update some attributes of a stored row: PostgreSQL and
                // SQLite check NOT NULL on the row it would insert before they detect the conflict.
                let is_stored = if connection.driver() == Driver::Sqlite {
                    // A SQLite transaction that reads first fails with "database is locked" when
                    // another one writes before it does. One that writes first waits its turn.
                    stored.update(locale_row.changes).await? > 0
                } else if stored.exists().await? {
                    stored.update(locale_row.changes).await?;
                    true
                } else {
                    false
                };
                if !is_stored {
                    connection
                        .table(columns.table())
                        .upsert(
                            locale_row.row,
                            [columns.foreign_key(), columns.locale()],
                            locale_row.updates,
                        )
                        .await?;
                }
            }
            Ok(())
        })
        .await
}

fn locale_rows<M: Translatable>(
    model: &M,
    columns: &TranslationColumns,
    translations: Translations,
) -> Result<Vec<LocaleRow>, TranslatableError> {
    let key = key_of(model).ok_or_else(|| TranslatableError::MissingColumn {
        model: M::META.name,
        column: M::META.key.name().to_owned(),
    })?;
    let created_at = M::Translation::META.created_at.map(|stamp| stamp.name);
    let updated_at = M::Translation::META.updated_at.map(|stamp| stamp.name);
    let now = laravel::now();

    translations
        .locales
        .into_iter()
        .map(|entry| {
            let stored = columns.qualified(columns.foreign_key()).eq(key.clone())
                & columns
                    .qualified(columns.locale())
                    .eq(entry.locale.as_str());
            let mut row = Values::new()
                .set(columns.foreign_key(), key.clone())
                .set(columns.locale(), entry.locale.as_str());
            let mut changes = Values::new();
            let mut updates = Vec::with_capacity(entry.attributes.len() + 1);
            for (attribute, value) in entry.attributes {
                let column = columns.attribute::<M>(&attribute)?;
                row = row.set(column, value.clone());
                changes = changes.set(column, value);
                updates.push(column);
            }
            // Only a new row takes the key: `updates` leaves it out, so a stored row keeps its own.
            if let KeySource::Generated(id) = <M::Translation as Model>::Key::source() {
                row = row.set(M::Translation::META.key.name(), id);
            }
            if let Some(created_at) = created_at {
                row = row.set(created_at, now.clone());
            }
            if let Some(updated_at) = updated_at {
                row = row.set(updated_at, now.clone());
                changes = changes.set(updated_at, now.clone());
                updates.push(updated_at);
            }
            Ok(LocaleRow {
                stored,
                changes,
                row,
                updates,
            })
        })
        .collect()
}
