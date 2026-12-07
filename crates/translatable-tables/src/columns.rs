use std::borrow::Cow;

use laravel::db::{Expr, Value, col};
use laravel::model::Model;

use crate::error::{TranslatableError, echoed};
use crate::translatable::Translatable;

const LOCALE_COLUMN: &str = "locale";

/// Every name here comes from `#[model]` declarations, never from input, because these names
/// become SQL identifiers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TranslationColumns {
    table: &'static str,
    foreign_key: &'static str,
    locale: &'static str,
    key: &'static str,
}

impl TranslationColumns {
    pub(crate) fn of<M: Translatable>() -> Result<Self, TranslatableError> {
        Ok(Self {
            table: M::Translation::META.table,
            foreign_key: declared_column::<M::Translation>(&M::translation_foreign_key())?,
            locale: declared_column::<M::Translation>(LOCALE_COLUMN)?,
            key: M::Translation::META.key.name(),
        })
    }

    pub(crate) const fn table(&self) -> &'static str {
        self.table
    }

    pub(crate) const fn foreign_key(&self) -> &'static str {
        self.foreign_key
    }

    pub(crate) const fn locale(&self) -> &'static str {
        self.locale
    }

    pub(crate) fn qualified(&self, column: &str) -> Expr {
        col(format!("{}.{column}", self.table))
    }

    pub(crate) fn attribute<M: Translatable>(
        &self,
        attribute: &str,
    ) -> Result<&'static str, TranslatableError> {
        let structural = [self.key, self.foreign_key, self.locale];
        if !M::TRANSLATED_ATTRIBUTES.contains(&attribute) || structural.contains(&attribute) {
            return Err(TranslatableError::UnknownAttribute {
                model: M::META.name,
                attribute: echoed(attribute),
            });
        }
        declared_column::<M::Translation>(attribute)
    }
}

pub(crate) fn locale_of<T: Model>(translation: &T) -> Option<Cow<'_, str>> {
    match column_value(translation, LOCALE_COLUMN)? {
        Value::Text(text) => text,
        _ => None,
    }
}

pub(crate) fn key_of<M: Model>(model: &M) -> Option<Value<'_>> {
    column_value(model, M::META.key.name())
}

fn column_value<'a, M: Model>(model: &'a M, column: &str) -> Option<Value<'a>> {
    M::META
        .columns
        .iter()
        .find(|field| field.name == column)
        .map(|field| (field.value)(model))
}

fn declared_column<T: Model>(name: &str) -> Result<&'static str, TranslatableError> {
    T::META
        .columns
        .iter()
        .find(|field| field.name == name)
        .map(|field| field.name)
        .ok_or_else(|| TranslatableError::MissingColumn {
            model: T::META.name,
            column: echoed(name),
        })
}
