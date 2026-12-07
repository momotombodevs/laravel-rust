use laravel::db::schema::{Blueprint, Change, Schema};
use laravel::str::Str;

/// Creates the translations table of `parent_table`, for a migration.
///
/// For `posts` it creates `post_translations` with an `id`, a `post_id` that references
/// `posts.id` and is deleted with its post, an indexed `locale`, the columns that `define` adds,
/// and a unique index on (`post_id`, `locale`):
///
/// ```no_run
/// // database/migrations/2026_12_07_000001_create_post_translations_table.rs
/// use laravel::db::AnyTransaction;
/// use laravel_translatable_tables::translations_table;
///
/// pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
///     translations_table(tx.schema(), "posts", |table| {
///         table.string("title");
///         table.text("body").nullable();
///     })
///     .await
/// }
/// ```
///
/// The parent's key must be an integer `id`, as `table.id()` creates. Write the migration by hand
/// for a UUID or ULID key.
pub fn translations_table<'a>(
    schema: Schema<'a>,
    parent_table: &str,
    define: impl FnOnce(&mut Blueprint),
) -> Change<'a> {
    let parent = parent_table.singular();
    let foreign_key = format!("{parent}_id");

    schema.create(format!("{parent}_translations"), |table| {
        table.id();
        table
            .foreign_id(foreign_key.as_str())
            .references(parent_table)
            .cascade_on_delete();
        table.string("locale").index();
        define(table);
        table.unique([foreign_key.as_str(), "locale"]);
    })
}
