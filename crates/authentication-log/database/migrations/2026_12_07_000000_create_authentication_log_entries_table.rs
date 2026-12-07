use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("authentication_log_entries", |table| {
            table.id();
            table.big_integer("user_id").nullable();
            table.ip_address("ip_address");
            table.string("user_agent").length(512);
            table.timestamp("login_at");
            table.boolean("login_successful");
            table.timestamp("logout_at").nullable();

            table.index(["user_id", "login_at"]);
            table.index("login_at");
        })
        .await
}
