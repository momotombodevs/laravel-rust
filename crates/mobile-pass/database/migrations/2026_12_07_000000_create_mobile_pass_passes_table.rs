use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mobile_pass_passes", |table| {
            table.id();
            table.string("serial_number").length(64).unique();
            table.string("pass_type").length(32);
            table.string("event_id").length(64);
            table.json("content");
            table.text("authentication_token");
            table.timestamps();

            table.index(["event_id", "updated_at"]);
        })
        .await
}
