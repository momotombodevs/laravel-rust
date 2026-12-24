use laravel::db::Transaction;
use laravel_translatable_tables::translations_table;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    translations_table(tx.schema(), "posts", |table| {
        table.string("title");
        table.text("body").nullable();
        table.string("secret").nullable();
        table.timestamps();
    })
    .await
}
