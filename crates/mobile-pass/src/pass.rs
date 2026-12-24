use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::Driver;
use laravel::http::Download;
use laravel::model::{create, update};
use laravel::stream::{self, StreamExt};
use laravel::time::ZonedDateTime;
use laravel::{db, task};

use crate::apple::{
    AppleSettings, AppleWallet, PKPASS_CONTENT_TYPE, PassIdentity, PushResult, WebService,
    event_ticket_pass, hex,
};
use crate::error::MobilePassError;
use crate::google::GoogleWallet;
use crate::models::{AppleMobilePassRegistration, MobilePass, PassType};
use crate::ticket::{
    Barcode, Colors, EventDetails, EventId, EventTicket, Labels, Rgb, is_identifier,
};

const CONCURRENT_PUSHES: usize = 16;
const REGISTRATIONS_PER_QUERY: usize = 1000;

/// Builds an event ticket for both wallets and saves it as a [`MobilePass`].
///
/// ```no_run
/// use laravel_mobile_pass::EventTicketPassBuilder;
///
/// # struct Guest { name: String, ticket_code: String }
/// # async fn issue(guest: Guest) -> laravel::Result<()> {
/// let pass = EventTicketPassBuilder::new("concert-2026-12-20")
///     .event_name("Lakeside Concert")
///     .event_start_date("2026-12-20T19:00:00-06:00[America/Managua]".parse()?)
///     .venue_name("Teatro Rubén Darío")
///     .attendee_name(&guest.name)
///     .barcode(&guest.ticket_code)
///     .save()
///     .await?;
/// # let _ = pass;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct EventTicketPassBuilder {
    event_id: String,
    serial_number: Option<String>,
    event_name: Option<String>,
    start_date: Option<ZonedDateTime>,
    end_date: Option<ZonedDateTime>,
    venue_name: Option<String>,
    venue_address: Option<String>,
    attendee_name: Option<String>,
    barcode: Option<Barcode>,
    colors: Colors,
    labels: Labels,
}

impl EventTicketPassBuilder {
    /// Starts a ticket for the event with this ID, which groups the event's tickets so they can
    /// be updated together. See [`EventId`] for the characters it may hold.
    pub fn new(event_id: impl Into<String>) -> Self {
        Self {
            event_id: event_id.into(),
            serial_number: None,
            event_name: None,
            start_date: None,
            end_date: None,
            venue_name: None,
            venue_address: None,
            attendee_name: None,
            barcode: None,
            colors: Colors::default(),
            labels: Labels::default(),
        }
    }

    /// Uses this serial number instead of a random one: 1 to 64 ASCII letters, digits, `.`, `_`
    /// or `-`, unique across passes.
    pub fn serial_number(mut self, serial_number: impl Into<String>) -> Self {
        self.serial_number = Some(serial_number.into());
        self
    }

    /// The event's name. Required.
    pub fn event_name(mut self, name: impl Into<String>) -> Self {
        self.event_name = Some(name.into());
        self
    }

    /// When the event starts, in the venue's time zone. Required.
    pub fn event_start_date(mut self, start: ZonedDateTime) -> Self {
        self.start_date = Some(start);
        self
    }

    /// When the event ends.
    pub fn event_end_date(mut self, end: ZonedDateTime) -> Self {
        self.end_date = Some(end);
        self
    }

    /// The venue's name. Required.
    pub fn venue_name(mut self, name: impl Into<String>) -> Self {
        self.venue_name = Some(name.into());
        self
    }

    /// The venue's address, one line per address line.
    pub fn venue_address(mut self, address: impl Into<String>) -> Self {
        self.venue_address = Some(address.into());
        self
    }

    /// The guest's name. Required.
    pub fn attendee_name(mut self, name: impl Into<String>) -> Self {
        self.attendee_name = Some(name.into());
        self
    }

    /// The ticket code, shown as a QR code with the code as text under it. Required.
    pub fn barcode(mut self, message: impl Into<String>) -> Self {
        self.barcode = Some(Barcode {
            message: message.into(),
            alt_text: None,
        });
        self
    }

    /// The ticket code as a QR code, with other text under it.
    pub fn barcode_with_text(
        mut self,
        message: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.barcode = Some(Barcode {
            message: message.into(),
            alt_text: Some(text.into()),
        });
        self
    }

    /// The pass background, in both wallets.
    pub fn background_color(mut self, color: Rgb) -> Self {
        self.colors.background = Some(color);
        self
    }

    /// The color of field values in Apple Wallet.
    pub fn foreground_color(mut self, color: Rgb) -> Self {
        self.colors.foreground = Some(color);
        self
    }

    /// The color of field labels in Apple Wallet.
    pub fn label_color(mut self, color: Rgb) -> Self {
        self.colors.label = Some(color);
        self
    }

    /// The labels and change messages, such as [`Labels::spanish`]. English by default.
    pub fn labels(mut self, labels: Labels) -> Self {
        self.labels = labels;
        self
    }

    /// Checks the ticket and returns its event ID and content, without saving anything.
    pub fn build(self) -> Result<(EventId, EventTicket), MobilePassError> {
        let required =
            |field: &'static str| MobilePassError::invalid_ticket(field, "it is required");
        let ticket = EventTicket {
            event: EventDetails {
                name: self.event_name.ok_or_else(|| required("event name"))?,
                start_date: self
                    .start_date
                    .ok_or_else(|| required("event start date"))?,
                end_date: self.end_date,
                venue_name: self.venue_name.ok_or_else(|| required("venue name"))?,
                venue_address: self.venue_address,
            },
            attendee_name: self
                .attendee_name
                .ok_or_else(|| required("attendee name"))?,
            barcode: self.barcode.ok_or_else(|| required("barcode"))?,
            colors: self.colors,
            labels: self.labels,
        };
        ticket.validate()?;
        Ok((self.event_id.parse()?, ticket))
    }

    /// Checks the ticket and stores it in `mobile_pass_passes`, with a random serial number
    /// (unless one was given) and a random Wallet authentication token.
    pub async fn save(self) -> laravel::Result<MobilePass> {
        let serial_number = match &self.serial_number {
            Some(serial_number) if is_identifier(serial_number, 64) => serial_number.clone(),
            Some(_) => {
                return Err(MobilePassError::invalid_ticket(
                    "serial number",
                    "use 1 to 64 ASCII letters, digits, `.`, `_` or `-`",
                )
                .into());
            }
            None => random_hex::<16>()?,
        };
        let (event_id, ticket) = self.build()?;
        let authentication_token = URL_SAFE_NO_PAD.encode(random_bytes::<32>()?);

        let pass = create!(MobilePass {
            serial_number,
            pass_type: PassType::EventTicket,
            event_id: event_id.as_str(),
            content: ticket,
            authentication_token: &authentication_token,
        })
        .await?;
        Ok(pass)
    }
}

/// What an update reached.
#[derive(Debug)]
#[non_exhaustive]
pub struct UpdateReport {
    /// How many passes were updated.
    pub passes: usize,
    /// Apple devices told to fetch the new pass.
    pub apple_notified: usize,
    /// Apple devices that could not be told, all of them when Apple Wallet is not configured; they
    /// still get the new pass the next time Wallet refreshes it.
    pub apple_failed: usize,
    /// Apple devices that no longer have the pass, whose registrations were deleted.
    pub apple_unregistered: usize,
    /// What happened in Google Wallet.
    pub google: GoogleUpdate,
}

impl UpdateReport {
    /// Whether every registered device was notified and Google Wallet has the change.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.apple_failed == 0 && !matches!(self.google, GoogleUpdate::Failed(_))
    }
}

/// What an update did in Google Wallet.
#[derive(Debug)]
#[non_exhaustive]
pub enum GoogleUpdate {
    /// Google Wallet has the change, and shows it on every saved ticket.
    Updated,
    /// The event has no tickets, so there was nothing to update.
    NoTickets,
    /// Google Wallet is not configured, so there was nothing to update.
    NotConfigured,
    /// Google Wallet refused the change or could not be reached.
    Failed(MobilePassError),
}

impl MobilePass {
    /// The pass with this serial number.
    pub async fn find_by_serial_number(serial_number: &str) -> laravel::Result<Option<Self>> {
        Self::first_where(Self::serial_number.eq(serial_number)).await
    }

    /// The signed `.pkpass` file for Apple Wallet. The equivalent of `generate()` in PHP.
    pub async fn generate(&self) -> laravel::Result<Vec<u8>> {
        let apple = laravel::resolve::<AppleWallet>().await?.settings()?;
        self.pkpass(apple).await
    }

    /// A response that adds the pass to Apple Wallet when opened on an iPhone. The equivalent of
    /// `download()` in PHP.
    pub async fn download(&self) -> laravel::Result<Download> {
        let file_name = format!("{}.pkpass", self.serial_number);
        let disposition = format!("inline; filename=\"{file_name}\"");
        Ok(Download::new(file_name, self.generate().await?)
            .content_type(PKPASS_CONTENT_TYPE)
            .with_header("content-disposition", disposition))
    }

    /// The "Add to Google Wallet" link, `https://pay.google.com/gp/v/save/{jwt}`. The equivalent of
    /// `addToWalletUrl()` in PHP for Google passes.
    ///
    /// It first creates or updates the event's class and the guest's ticket in Google Wallet, so
    /// the signed JWT only names the ticket and stays within the length Google accepts.
    pub async fn google_wallet_url(&self) -> laravel::Result<String> {
        let google = laravel::resolve::<GoogleWallet>().await?.settings()?;
        // This writes the event that every guest sees, so it can't come from a stale model or replica.
        let current = Self::query()
            .filter(Self::id.eq(self.id))
            .use_write_connection()
            .first_or_fail()
            .await?;
        Ok(google
            .save_url(&current.event_id, &current.serial_number, &current.content)
            .await?)
    }

    /// Changes this guest's ticket, such as the guest's name or ticket code, then tells their
    /// devices and Google Wallet. To change the event itself, use
    /// [`update_event`](Self::update_event), which changes every ticket of the event.
    ///
    /// The change applies to the stored ticket, and the model is loaded again with the result.
    ///
    /// ```no_run
    /// # async fn rename(pass: &mut laravel_mobile_pass::MobilePass) -> laravel::Result<()> {
    /// let report = pass.update_ticket(|ticket| ticket.attendee_name = "Ana María López".into()).await?;
    /// # let _ = report;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn update_ticket(
        &mut self,
        change: impl FnOnce(&mut EventTicket),
    ) -> laravel::Result<UpdateReport> {
        let id = self.id;
        // The model may be older than the last change, so the stored ticket is the one to change.
        *self = db::transaction(async |_| {
            wait_for_sqlite_writers().await?;
            let mut pass = Self::query()
                .filter(Self::id.eq(id))
                .lock_for_update()
                .first_or_fail()
                .await?;
            let mut content = pass.content.clone();
            change(&mut content);
            if content.event != pass.content.event {
                return Err(MobilePassError::invalid_ticket(
                    "event",
                    "change the event of every ticket with MobilePass::update_event",
                )
                .into());
            }
            content.validate()?;
            update!(pass { content: content }).await?;
            Ok(pass)
        })
        .await?;

        let google = match laravel::resolve::<GoogleWallet>().await?.settings() {
            Ok(google) => google_outcome(
                google
                    .update_ticket(&self.event_id, &self.serial_number, &self.content)
                    .await,
            ),
            Err(error) => google_unavailable(error),
        };
        let apple = notify_apple(&[self.id]).await?;
        Ok(UpdateReport::new(1, apple, google))
    }

    /// Changes the event of every ticket with this event ID, such as its start time or venue,
    /// then tells every registered Apple device and updates the event in Google Wallet, which
    /// shows the change on every saved ticket.
    ///
    /// ```no_run
    /// # use laravel_mobile_pass::MobilePass;
    /// # async fn postpone(new_start: laravel::time::ZonedDateTime) -> laravel::Result<()> {
    /// let report = MobilePass::update_event("concert-2026-12-20", |event| {
    ///     event.start_date = new_start.clone();
    /// })
    /// .await?;
    /// # let _ = report;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn update_event(
        event_id: &str,
        change: impl Fn(&mut EventDetails),
    ) -> laravel::Result<UpdateReport> {
        let event_id: EventId = event_id.parse()?;
        let event = event_id.as_str();
        let (passes, end_date_removed) = db::transaction(async move |_| {
            wait_for_sqlite_writers().await?;
            let mut passes = Self::query()
                .filter(Self::event_id.eq(event))
                .order_by(Self::id)
                .lock_for_update()
                .get()
                .await?;
            let mut end_date_removed = false;
            for pass in &mut passes {
                let mut content = pass.content.clone();
                change(&mut content.event);
                content.validate()?;
                end_date_removed |=
                    pass.content.event.end_date.is_some() && content.event.end_date.is_none();
                update!(pass { content: content }).await?;
            }
            Ok((passes, end_date_removed))
        })
        .await?;

        let google = match (
            laravel::resolve::<GoogleWallet>().await?.settings(),
            passes.first(),
        ) {
            (Ok(google), Some(pass)) => google_outcome(
                google
                    .update_event(event_id.as_str(), &pass.content, end_date_removed)
                    .await,
            ),
            (Ok(_), None) => GoogleUpdate::NoTickets,
            (Err(error), _) => google_unavailable(error),
        };
        let ids: Vec<i64> = passes.iter().map(|pass| pass.id).collect();
        let apple = notify_apple(&ids).await?;
        Ok(UpdateReport::new(passes.len(), apple, google))
    }

    pub(crate) async fn pkpass(&self, apple: Arc<AppleSettings>) -> laravel::Result<Vec<u8>> {
        let identity = PassIdentity {
            team_id: &apple.team_id,
            pass_type_id: &apple.pass_type_id,
            organization_name: &apple.organization_name,
            serial_number: &self.serial_number,
        };
        let web_service = apple.web_service_url.as_deref().map(|url| WebService {
            url,
            authentication_token: &self.authentication_token,
        });
        let pass_json = event_ticket_pass(&self.content, &identity, web_service.as_ref());
        // Signing and compressing take long enough to hold up the other requests of the thread.
        Ok(task::spawn_blocking(move || apple.package(&pass_json)).await??)
    }

    pub(crate) fn has_authentication_token(&self, presented: &str) -> bool {
        use subtle::ConstantTimeEq;
        bool::from(
            self.authentication_token
                .as_bytes()
                .ct_eq(presented.as_bytes()),
        )
    }
}

impl UpdateReport {
    fn new(passes: usize, apple: AppleNotifications, google: GoogleUpdate) -> Self {
        Self {
            passes,
            apple_notified: apple.notified,
            apple_failed: apple.failed,
            apple_unregistered: apple.unregistered,
            google,
        }
    }
}

fn google_unavailable(error: MobilePassError) -> GoogleUpdate {
    match error {
        MobilePassError::NotConfigured { .. } => GoogleUpdate::NotConfigured,
        error => GoogleUpdate::Failed(error),
    }
}

fn google_outcome(result: Result<(), MobilePassError>) -> GoogleUpdate {
    match result {
        Ok(()) => GoogleUpdate::Updated,
        Err(error) => GoogleUpdate::Failed(error),
    }
}

/// Makes a transaction on SQLite, which has no row locks, wait for the one that is writing. A
/// transaction that reads first fails with "database is locked" when another one writes before it
/// does, and an update takes its turn to write even when it changes no row.
async fn wait_for_sqlite_writers() -> laravel::Result<()> {
    if db::default_connection()?.driver() == Driver::Sqlite {
        db::query!("UPDATE mobile_pass_passes SET id = id WHERE id IS NULL")
            .update()
            .await?;
    }
    Ok(())
}

#[derive(Debug, Default, Clone, Copy)]
struct AppleNotifications {
    notified: usize,
    failed: usize,
    unregistered: usize,
}

async fn notify_apple(pass_ids: &[i64]) -> laravel::Result<AppleNotifications> {
    let mut registrations = Vec::new();
    for ids in pass_ids.chunks(REGISTRATIONS_PER_QUERY) {
        registrations.extend(
            AppleMobilePassRegistration::query()
                .filter(AppleMobilePassRegistration::mobile_pass_id.is_in(ids.to_vec()))
                .get()
                .await?,
        );
    }
    let mut outcome = AppleNotifications::default();
    if registrations.is_empty() {
        return Ok(outcome);
    }

    let apple = match laravel::resolve::<AppleWallet>().await?.settings() {
        Ok(apple) => apple,
        // The change is already saved, so this isn't an error of the update.
        Err(error) => {
            tracing::warn!(
                target: "laravel_mobile_pass",
                %error,
                "Apple devices could not be told about a pass update",
            );
            outcome.failed = registrations.len();
            return Ok(outcome);
        }
    };
    // Owned items: with borrowed ones the future isn't `Send`, and no handler or job could await it.
    let results: Vec<(i64, PushResult)> = stream::iter(registrations)
        .map(|registration| {
            let apple = &apple;
            async move { (registration.id, apple.push(&registration.push_token).await) }
        })
        .buffer_unordered(CONCURRENT_PUSHES)
        .collect()
        .await;

    let mut gone = Vec::new();
    for (id, result) in results {
        match result {
            PushResult::Sent => outcome.notified += 1,
            PushResult::Failed => outcome.failed += 1,
            PushResult::Unregistered => {
                outcome.unregistered += 1;
                gone.push(id);
            }
        }
    }
    if !gone.is_empty() {
        AppleMobilePassRegistration::query()
            .filter(AppleMobilePassRegistration::id.is_in(gone))
            .delete()
            .await?;
    }
    Ok(outcome)
}

fn random_bytes<const N: usize>() -> Result<[u8; N], MobilePassError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(MobilePassError::signing)?;
    Ok(bytes)
}

fn random_hex<const N: usize>() -> Result<String, MobilePassError> {
    Ok(hex(&random_bytes::<N>()?))
}
