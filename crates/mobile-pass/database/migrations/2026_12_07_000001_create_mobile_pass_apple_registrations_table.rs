use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mobile_pass_apple_registrations", |table| {
            table.id();
            table
                .foreign_id("mobile_pass_id")
                .references("mobile_pass_passes")
                .cascade_on_delete();
            table
                .string("device_library_identifier")
                .length(128)
                .index();
            table.string("push_token").length(200);
            table.timestamps();

            // The name Laravel would give it is too long for MySQL.
            table
                .unique(["mobile_pass_id", "device_library_identifier"])
                .name("mobile_pass_apple_registrations_pass_device_unique");
        })
        .await
}
