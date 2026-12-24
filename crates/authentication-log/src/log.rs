use laravel::cache;
use laravel::db::{self, col, values};
use laravel::http::Request;
use laravel::notification::{self, Notification};
use laravel::time::{Span, Timestamp, ZonedDateTime};

use crate::config::AuthenticationLogConfig;
use crate::device::{Device, is_same_browser};
use crate::entry::{AuthenticationLogEntry, TABLE};
use crate::error::AuthenticationLogError;
use crate::notifications::{AuthenticationLogRecipients, FailedLogin, NewDevice, Recipient};

/// Records sign-ins and sign-outs, and reads a user's history.
///
/// The package doesn't listen for Laravel's authentication events, so call it from your login and
/// logout handlers:
///
/// ```no_run
/// use laravel::auth::Auth;
/// use laravel::db::col;
/// use laravel::prelude::*;
/// use laravel::validation::{ValidRequest, invalid};
/// use laravel_authentication_log::AuthenticationLog;
///
/// pub async fn login(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
///     let Some(user) = auth.validate(&login.email, &login.password).await? else {
///         let account = User::query().filter(col("email").eq(&login.email)).first().await?;
///         AuthenticationLog::failed(login.request(), account.map(|user| user.id)).await?;
///
///         invalid!(email => "These credentials do not match our records.");
///     };
///
///     auth.login(&user).remember(login.remember).await?;
///     AuthenticationLog::login(login.request(), user.id).await?;
///
///     Ok(Redirect::intended(dashboard::show, ()))
/// }
/// # use laravel::auth::{Authenticatable, RememberToken};
/// # use laravel::hash::{Password, PasswordHash};
/// # #[laravel::model::model]
/// # #[derive(Authenticatable)]
/// # pub struct User { id: i64, email: String, #[serde(skip)] password: PasswordHash, #[serde(skip)] remember_token: Option<RememberToken> }
/// # #[laravel::input]
/// # #[validate(anyone)]
/// # pub struct Login { email: String, password: Password, remember: bool }
/// # mod dashboard { pub async fn show() -> &'static str { "" } }
/// ```
///
/// User IDs are `i64`, the type of an `id()` column and of a model's ID.
#[derive(Debug, Clone, Copy)]
pub struct AuthenticationLog;

impl AuthenticationLog {
    /// Record a successful sign-in from this request's IP address and browser.
    ///
    /// When the user has signed in before, but never from this IP address and browser, the
    /// user is sent a [`NewDevice`] notification, unless `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE`
    /// is off. An update of the browser or its system isn't a new device. A notification that fails is reported, not returned, so the sign-in still
    /// succeeds.
    ///
    /// # Errors
    ///
    /// Fails when the entry can't be read or written, or when the service provider isn't
    /// registered.
    pub async fn login(request: &Request, user_id: i64) -> laravel::Result<()> {
        let config = settings()?;
        let device = Device::of(request);

        let is_new_device = config.notify_new_device && is_new_device(user_id, &device).await?;
        let login_at = record(Some(user_id), &device, true).await?;

        if is_new_device {
            notify(
                user_id,
                NewDevice {
                    ip_address: device.ip_address,
                    user_agent: device.user_agent,
                    login_at,
                },
            )
            .await;
        }

        Ok(())
    }

    /// Record a failed sign-in from this request's IP address and browser.
    ///
    /// Pass the ID of the account the attempt was for when it exists, and `None` otherwise.
    /// With `AUTHENTICATION_LOG_NOTIFY_FAILED` on, a known account's user is sent a
    /// [`FailedLogin`] notification, at most one per `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW`
    /// minutes, counted in the application's cache. When the cache or the send fails, the
    /// error is reported, not returned, and no notification is sent; the next failed sign-in
    /// tries again.
    ///
    /// # Errors
    ///
    /// Fails when the entry can't be written, or when the service provider isn't registered.
    pub async fn failed(request: &Request, user_id: Option<i64>) -> laravel::Result<()> {
        let config = settings()?;
        let device = Device::of(request);

        let login_at = record(user_id, &device, false).await?;

        if let Some(user_id) = user_id.filter(|_| config.notify_failed) {
            match claim_failed_notification(user_id, config.failed_notify_window).await {
                Ok(true) => {
                    let sent = notify(
                        user_id,
                        FailedLogin {
                            ip_address: device.ip_address,
                            user_agent: device.user_agent,
                            login_at,
                        },
                    )
                    .await;
                    if !sent {
                        // Let the next failed attempt send it.
                        release_failed_notification(user_id).await;
                    }
                }
                Ok(false) => {}
                Err(error) => laravel::report(error),
            }
        }

        Ok(())
    }

    /// Record that the user signed out: set `logout_at` on the user's latest successful sign-in
    /// from this request's IP address and browser, whatever its version, that is still open.
    ///
    /// When no such sign-in is open, it changes nothing.
    ///
    /// # Errors
    ///
    /// Fails when the entry can't be read or written.
    pub async fn logout(request: &Request, user_id: i64) -> laravel::Result<()> {
        let device = Device::of(request);

        let open: Vec<AuthenticationLogEntry> = db::table(TABLE)
            .filter(
                col("user_id").eq(user_id)
                    & col("ip_address").eq(device.ip_address)
                    & col("login_successful").eq(true)
                    & col("logout_at").is_null(),
            )
            .order_by(col("login_at").desc())
            .order_by(col("id").desc())
            .get()
            .await?;
        let latest = open
            .iter()
            .find(|entry| is_same_browser(&entry.user_agent, &device.user_agent));

        if let Some(AuthenticationLogEntry { id, .. }) = latest {
            db::table(TABLE)
                .filter(col("id").eq(*id) & col("logout_at").is_null())
                .update(values! { logout_at: laravel::now().timestamp() })
                .await?;
        }

        Ok(())
    }

    /// The user's latest `limit` entries, newest first, failed attempts included.
    ///
    /// # Errors
    ///
    /// Fails when the entries can't be read.
    pub async fn for_user(
        user_id: i64,
        limit: u32,
    ) -> laravel::Result<Vec<AuthenticationLogEntry>> {
        db::table(TABLE)
            .filter(col("user_id").eq(user_id))
            .order_by(col("login_at").desc())
            .order_by(col("id").desc())
            .limit(u64::from(limit))
            .get()
            .await
    }

    /// When the user last signed in successfully, or `None` if they never have.
    ///
    /// # Errors
    ///
    /// Fails when the entries can't be read.
    pub async fn last_login_at(user_id: i64) -> laravel::Result<Option<Timestamp>> {
        db::table(TABLE)
            .filter(col("user_id").eq(user_id) & col("login_successful").eq(true))
            .max("login_at")
            .await
    }

    /// Delete the entries older than `AUTHENTICATION_LOG_PURGE_DAYS` days, and return how many
    /// were deleted. The `authentication-log:purge` command calls it.
    ///
    /// Each user's last successful sign-in is kept, however old it is. Without it, the user would
    /// look like one who never signed in, and a sign-in from a new device would send no
    /// [`NewDevice`] notification. [`forget_user`](Self::forget_user) deletes it too.
    ///
    /// # Errors
    ///
    /// Fails when the setting is out of range, the provider isn't registered, or the entries
    /// can't be deleted.
    pub async fn purge() -> laravel::Result<u64> {
        let cutoff = purge_cutoff(&laravel::now(), settings()?.purge_days)?;

        let last_sign_ins = db::table(TABLE)
            .select((col("id").max().alias("id"),))
            .filter(col("login_successful").eq(true))
            .group_by(["user_id"]);
        // MySQL doesn't let a delete read the table it deletes from, except as a derived table.
        let kept = db::table(db::sub(last_sign_ins, "last_sign_ins")).select(["id"]);

        db::table(TABLE)
            .filter(col("login_at").lt(cutoff) & col("id").is_not_in(kept))
            .delete()
            .await
    }

    /// Delete every entry of the user, such as when they delete their account or ask for their
    /// data to be erased. Returns how many were deleted.
    ///
    /// # Errors
    ///
    /// Fails when the entries can't be deleted.
    pub async fn forget_user(user_id: i64) -> laravel::Result<u64> {
        db::table(TABLE)
            .filter(col("user_id").eq(user_id))
            .delete()
            .await
    }
}

fn settings() -> Result<AuthenticationLogConfig, AuthenticationLogError> {
    laravel::config()
        .get::<AuthenticationLogConfig>()
        .cloned()
        .ok_or(AuthenticationLogError::ProviderNotRegistered)
}

async fn is_new_device(user_id: i64, device: &Device) -> laravel::Result<bool> {
    let successful =
        db::table(TABLE).filter(col("user_id").eq(user_id) & col("login_successful").eq(true));

    if !successful.exists().await? {
        return Ok(false);
    }

    let seen: Vec<String> = successful
        .filter(col("ip_address").eq(device.ip_address))
        .distinct()
        .pluck("user_agent")
        .await?;

    Ok(!seen
        .iter()
        .any(|user_agent| is_same_browser(user_agent, &device.user_agent)))
}

async fn record(
    user_id: Option<i64>,
    device: &Device,
    successful: bool,
) -> laravel::Result<Timestamp> {
    let login_at = laravel::now().timestamp();

    db::table(TABLE)
        .insert(values! {
            user_id: user_id,
            ip_address: device.ip_address,
            user_agent: device.user_agent.as_str(),
            login_at: login_at,
            login_successful: successful,
        })
        .await?;

    Ok(login_at)
}

/// Sends the notification, and returns whether that worked. A failure is reported.
async fn notify<T: Notification<Recipient>>(user_id: i64, notification: T) -> bool {
    match send(user_id, notification).await {
        Ok(()) => true,
        Err(error) => {
            laravel::report(error);
            false
        }
    }
}

async fn send<T: Notification<Recipient>>(user_id: i64, notification: T) -> laravel::Result<()> {
    let recipients = laravel::resolve::<AuthenticationLogRecipients>().await?;
    match recipients.find(user_id).await? {
        Some(recipient) => notification::to(&recipient).queue(notification).await,
        None => Ok(()),
    }
}

async fn claim_failed_notification(user_id: i64, window_minutes: u32) -> laravel::Result<bool> {
    let window = failed_notify_window(&laravel::now(), window_minutes)?;

    cache::add(&failed_notification_key(user_id), true, window).await
}

async fn release_failed_notification(user_id: i64) {
    if let Err(error) = cache::forget(&failed_notification_key(user_id)).await {
        laravel::report(error);
    }
}

fn failed_notification_key(user_id: i64) -> String {
    format!("authentication_log:failed:{user_id}")
}

fn failed_notify_window(now: &ZonedDateTime, minutes: u32) -> Result<Span, AuthenticationLogError> {
    let invalid = || AuthenticationLogError::InvalidFailedNotifyWindow { minutes };
    if minutes == 0 {
        return Err(invalid());
    }

    let window = Span::new()
        .try_minutes(i64::from(minutes))
        .map_err(|_| invalid())?;
    now.checked_add(window).map_err(|_| invalid())?;

    Ok(window)
}

fn purge_cutoff(now: &ZonedDateTime, days: u32) -> Result<Timestamp, AuthenticationLogError> {
    let invalid = || AuthenticationLogError::InvalidPurgeDays { days };
    if days == 0 {
        return Err(invalid());
    }

    let window = Span::new()
        .try_days(i64::from(days))
        .map_err(|_| invalid())?;

    now.checked_sub(window)
        .map(|cutoff| cutoff.timestamp())
        .map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> ZonedDateTime {
        "2026-12-07T12:00:00+00:00[UTC]".parse().unwrap()
    }

    #[test]
    fn the_cutoff_is_that_many_days_before_now() {
        let cutoff = purge_cutoff(&now(), 365).unwrap();

        assert_eq!(cutoff, "2025-12-07T12:00:00Z".parse::<Timestamp>().unwrap());
    }

    #[test]
    fn a_failed_notify_window_of_zero_or_too_many_minutes_is_rejected() {
        assert!(failed_notify_window(&now(), 60).is_ok());
        assert!(matches!(
            failed_notify_window(&now(), 0),
            Err(AuthenticationLogError::InvalidFailedNotifyWindow { minutes: 0 })
        ));
        assert!(failed_notify_window(&now(), u32::MAX).is_err());
    }

    #[test]
    fn zero_days_is_rejected_rather_than_deleting_everything() {
        assert!(matches!(
            purge_cutoff(&now(), 0),
            Err(AuthenticationLogError::InvalidPurgeDays { days: 0, .. })
        ));
    }

    #[test]
    fn a_window_past_the_earliest_date_is_rejected() {
        assert!(purge_cutoff(&now(), 5_000_000).is_err());
        assert!(purge_cutoff(&now(), u32::MAX).is_err());
    }
}
