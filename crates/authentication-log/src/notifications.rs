use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;

use laravel::mail::{Address, Message};
use laravel::notification;
use laravel::notification::ReceivesMail;
use laravel::time::Timestamp;

use crate::device::describe_user_agent;

/// Who receives the package's notifications: the email address of the user an entry belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipient {
    /// The address the notification is emailed to.
    pub address: Address,
}

impl Recipient {
    /// A recipient at this address.
    pub fn new(address: Address) -> Self {
        Self { address }
    }
}

impl ReceivesMail for Recipient {
    fn mail_address(&self) -> Option<Address> {
        Some(self.address.clone())
    }
}

type FindAddress = dyn Fn(i64) -> Pin<Box<dyn Future<Output = laravel::Result<Option<Address>>> + Send>>
    + Send
    + Sync;

/// Finds the email address of a user ID, so the package can notify that user.
///
/// The package knows users only by their ID. Register this service in `src/app.rs` to tell it
/// where your users' addresses are; without it, no notification is sent:
///
/// ```no_run
/// use laravel::Application;
/// use laravel::mail::Address;
/// use laravel_authentication_log::AuthenticationLogRecipients;
///
/// let app = Application::configure().with_services(|app| {
///     app.instance(AuthenticationLogRecipients::new(|user_id| async move {
///         let user = User::find(user_id).await?;
///
///         Ok(user.map(|user| Address::new(user.email).with_name(user.name)))
///     }));
/// });
/// # let _ = app;
/// # #[laravel::model::model]
/// # pub struct User { id: i64, email: String, name: String }
/// ```
///
/// Return `Ok(None)` to skip a user.
#[derive(Clone, Default)]
pub struct AuthenticationLogRecipients {
    find: Option<Arc<FindAddress>>,
}

impl AuthenticationLogRecipients {
    /// Recipients found by `find`, which receives a user ID.
    pub fn new<F, Fut>(find: F) -> Self
    where
        F: Fn(i64) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Address>>> + Send + 'static,
    {
        Self {
            find: Some(Arc::new(move |user_id| Box::pin(find(user_id)))),
        }
    }

    pub(crate) async fn find(&self, user_id: i64) -> laravel::Result<Option<Recipient>> {
        let Some(find) = &self.find else {
            return Ok(None);
        };

        Ok(find(user_id).await?.map(Recipient::new))
    }
}

impl fmt::Debug for AuthenticationLogRecipients {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthenticationLogRecipients")
            .field("configured", &self.find.is_some())
            .finish()
    }
}

/// Sent when a user signs in from an IP address and browser they have not signed in from
/// before. Their first sign-in never sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewDevice {
    /// The IP address of the sign-in.
    pub ip_address: IpAddr,
    /// The browser's `User-Agent` header, as stored in the log. The client wrote it, so the email
    /// names only the browser and system in it, if they are known ones.
    pub user_agent: String,
    /// When the sign-in happened.
    pub login_at: Timestamp,
}

#[notification]
impl NewDevice {
    fn mail(&self, _recipient: &Recipient) -> Message {
        Message::new()
            .subject("New sign-in to your account")
            .text(format!(
                "Your account was signed in to from a device we have not seen before.\n\n{}\n\
                 If this was you, there is nothing to do. If it was not, change your password \
                 right away.\n",
                describe_attempt(self.login_at, self.ip_address, &self.user_agent),
            ))
    }
}

/// Sent when a sign-in to a user's account fails, if `AUTHENTICATION_LOG_NOTIFY_FAILED` is on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct FailedLogin {
    /// The IP address of the attempt.
    pub ip_address: IpAddr,
    /// The browser's `User-Agent` header, as stored in the log. The client wrote it, so the email
    /// names only the browser and system in it, if they are known ones.
    pub user_agent: String,
    /// When the attempt happened.
    pub login_at: Timestamp,
}

#[notification]
impl FailedLogin {
    fn mail(&self, _recipient: &Recipient) -> Message {
        Message::new()
            .subject("Failed sign-in to your account")
            .text(format!(
                "Someone tried to sign in to your account and failed.\n\n{}\n\
                 If this was not you, consider changing your password.\n",
                describe_attempt(self.login_at, self.ip_address, &self.user_agent),
            ))
    }
}

fn describe_attempt(login_at: Timestamp, ip_address: IpAddr, user_agent: &str) -> String {
    format!(
        "Time: {} UTC\nIP address: {ip_address}\nBrowser: {}\n",
        login_at.strftime("%Y-%m-%d %H:%M:%S"),
        describe_user_agent(user_agent),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_an_attempt_without_a_user_agent() {
        let login_at: Timestamp = "2026-12-07T10:30:00Z".parse().unwrap();

        assert_eq!(
            describe_attempt(login_at, "203.0.113.7".parse().unwrap(), ""),
            "Time: 2026-12-07 10:30:00 UTC\nIP address: 203.0.113.7\nBrowser: Unknown\n",
        );
    }
}
