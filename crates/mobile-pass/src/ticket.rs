use std::fmt;
use std::str::FromStr;

use laravel::db;
use laravel::time::ZonedDateTime;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::MobilePassError;

const MAX_TEXT: usize = 200;
const MAX_BARCODE: usize = 512;

/// What an event ticket shows, in Apple Wallet and in Google Wallet.
///
/// Build one with [`EventTicketPassBuilder`](crate::EventTicketPassBuilder). Change an issued
/// ticket with [`MobilePass::update_ticket`](crate::MobilePass::update_ticket), or every ticket of an event
/// with [`MobilePass::update_event`](crate::MobilePass::update_event).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, db::Json)]
#[non_exhaustive]
pub struct EventTicket {
    /// The event, shared by every ticket with the same event ID.
    pub event: EventDetails,
    /// The guest's name.
    pub attendee_name: String,
    /// The ticket code, shown as a QR code.
    pub barcode: Barcode,
    /// The pass colors. Google Wallet uses only the background color.
    pub colors: Colors,
    /// The field labels and change messages, in the language of the ticket.
    pub labels: Labels,
}

/// The event a ticket admits to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventDetails {
    /// The event's name.
    pub name: String,
    /// When the event starts, in the venue's time zone.
    pub start_date: ZonedDateTime,
    /// When the event ends, if known.
    pub end_date: Option<ZonedDateTime>,
    /// The venue's name.
    pub venue_name: String,
    /// The venue's address, one line per address line.
    pub venue_address: Option<String>,
}

/// The ticket code, shown as a QR code in both wallets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Barcode {
    /// What the QR code encodes, such as the ticket code the door scanner reads.
    pub message: String,
    /// The text shown under the QR code. Defaults to the message.
    pub alt_text: Option<String>,
}

/// Pass colors. Apple Wallet picks readable defaults for any color left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Colors {
    /// The pass background.
    pub background: Option<Rgb>,
    /// Field values (Apple Wallet only).
    pub foreground: Option<Rgb>,
    /// Field labels (Apple Wallet only).
    pub label: Option<Rgb>,
}

/// The text around the ticket's values. Google Wallet labels its fields itself, in the guest's
/// language, so these apply to Apple Wallet, except `language`, which also tells Google Wallet
/// which language the event name and venue are written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Labels {
    /// The BCP 47 language of the ticket's text, such as `en` or `es`.
    pub language: String,
    /// The label of the event name.
    pub event: String,
    /// The label of the start date.
    pub date: String,
    /// The label of the venue.
    pub venue: String,
    /// The label of the guest's name.
    pub attendee: String,
    /// The notification shown when the start date changes. It must contain `%@`, which Wallet
    /// replaces with the new date.
    pub date_changed: String,
    /// The notification shown when the venue changes. It must contain `%@`, which Wallet replaces
    /// with the new venue.
    pub venue_changed: String,
}

impl Default for Labels {
    fn default() -> Self {
        Self {
            language: "en".to_owned(),
            event: "Event".to_owned(),
            date: "Date".to_owned(),
            venue: "Venue".to_owned(),
            attendee: "Guest".to_owned(),
            date_changed: "The event now starts %@.".to_owned(),
            venue_changed: "The event moved to %@.".to_owned(),
        }
    }
}

impl Labels {
    /// Spanish labels.
    #[must_use]
    pub fn spanish() -> Self {
        Self {
            language: "es".to_owned(),
            event: "Evento".to_owned(),
            date: "Fecha".to_owned(),
            venue: "Lugar".to_owned(),
            attendee: "Invitado".to_owned(),
            date_changed: "El evento ahora empieza %@.".to_owned(),
            venue_changed: "El evento cambió a %@.".to_owned(),
        }
    }

    /// Checks that the change messages have the `%@` Apple requires. It is apart from
    /// `EventTicket::validate` because tickets stored by version 0.1 may lack it, and they must
    /// still accept other changes.
    pub(crate) fn validate_change_messages(&self) -> Result<(), MobilePassError> {
        for (field, message) in [
            ("date change message", &self.date_changed),
            ("venue change message", &self.venue_changed),
        ] {
            if !message.contains("%@") {
                return Err(MobilePassError::invalid_ticket(
                    field,
                    "it needs `%@` where the new value goes",
                ));
            }
        }
        Ok(())
    }
}

/// A color, written as `#rrggbb`.
///
/// ```
/// use laravel_mobile_pass::Rgb;
///
/// let blue: Rgb = "#1d4ed8".parse()?;
/// assert_eq!(blue.to_string(), "#1d4ed8");
/// # Ok::<(), laravel_mobile_pass::MobilePassError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    /// Red, from 0 to 255.
    pub red: u8,
    /// Green, from 0 to 255.
    pub green: u8,
    /// Blue, from 0 to 255.
    pub blue: u8,
}

impl Rgb {
    pub(crate) fn css(self) -> String {
        format!("rgb({}, {}, {})", self.red, self.green, self.blue)
    }
}

impl FromStr for Rgb {
    type Err = MobilePassError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid =
            || MobilePassError::invalid_ticket("color", format!("`{text}` is not #rrggbb"));
        let hex = text.strip_prefix('#').ok_or_else(invalid)?;
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let channel = |range| {
            hex.get(range)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .ok_or_else(invalid)
        };
        Ok(Self {
            red: channel(0..2)?,
            green: channel(2..4)?,
            blue: channel(4..6)?,
        })
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// The identifier that groups the tickets of one event, such as `concert-2026-12-20`.
///
/// It becomes part of the Google Wallet class ID, so it holds 1 to 64 ASCII letters, digits,
/// `.`, `_` or `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EventId(String);

impl EventId {
    /// The identifier as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for EventId {
    type Err = MobilePassError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if is_identifier(text, 64) {
            Ok(Self(text.to_owned()))
        } else {
            Err(MobilePassError::invalid_ticket(
                "event ID",
                "use 1 to 64 ASCII letters, digits, `.`, `_` or `-`",
            ))
        }
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub(crate) fn is_identifier(text: &str, max_length: usize) -> bool {
    (1..=max_length).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

impl EventTicket {
    pub(crate) fn validate(&self) -> Result<(), MobilePassError> {
        text("event name", &self.event.name, MAX_TEXT)?;
        text("venue name", &self.event.venue_name, MAX_TEXT)?;
        if let Some(address) = &self.event.venue_address {
            text("venue address", address, MAX_TEXT * 2)?;
        }
        text("attendee name", &self.attendee_name, MAX_TEXT)?;
        text("barcode", &self.barcode.message, MAX_BARCODE)?;
        if let Some(alt_text) = &self.barcode.alt_text {
            text("barcode text", alt_text, MAX_TEXT)?;
        }
        if let Some(end) = &self.event.end_date
            && end.timestamp() < self.event.start_date.timestamp()
        {
            return Err(MobilePassError::invalid_ticket(
                "end date",
                "the event ends before it starts",
            ));
        }
        let labels = &self.labels;
        for (field, value) in [
            ("language", &labels.language),
            ("event label", &labels.event),
            ("date label", &labels.date),
            ("venue label", &labels.venue),
            ("attendee label", &labels.attendee),
            ("date change message", &labels.date_changed),
            ("venue change message", &labels.venue_changed),
        ] {
            text(field, value, MAX_TEXT)?;
        }
        Ok(())
    }
}

fn text(field: &'static str, value: &str, max_chars: usize) -> Result<(), MobilePassError> {
    if value.trim().is_empty() {
        return Err(MobilePassError::invalid_ticket(field, "it is empty"));
    }
    if value.chars().count() > max_chars {
        return Err(MobilePassError::invalid_ticket(
            field,
            format!("it is longer than {max_chars} characters"),
        ));
    }
    if value
        .chars()
        .any(|character| character.is_control() && character != '\n')
    {
        return Err(MobilePassError::invalid_ticket(
            field,
            "it contains control characters",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_parse_from_hex() {
        let color: Rgb = "#0A80ff".parse().unwrap();
        assert_eq!(color.css(), "rgb(10, 128, 255)");
        assert_eq!(color.to_string(), "#0a80ff");
        assert!("0a80ff".parse::<Rgb>().is_err());
        assert!("#0a80f".parse::<Rgb>().is_err());
        assert!("#0a80fg".parse::<Rgb>().is_err());
        assert!("#ñañaña".parse::<Rgb>().is_err());
    }

    #[test]
    fn event_ids_are_safe_identifiers() {
        assert!("concert-2026.vip_1".parse::<EventId>().is_ok());
        for bad in ["", "a b", "../x", "x/y", "ñ", &"a".repeat(65)] {
            assert!(bad.parse::<EventId>().is_err(), "{bad:?} was accepted");
        }
    }
}
