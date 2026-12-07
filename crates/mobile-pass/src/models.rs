use laravel::Enum;
use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::ticket::EventTicket;

/// The kind of pass. Only event tickets exist in this version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PassType {
    /// An event ticket.
    EventTicket,
}

/// An issued pass, stored in `mobile_pass_passes`. The same row serves the guest's Apple Wallet
/// pass and Google Wallet ticket.
///
/// Create one with [`EventTicketPassBuilder::save`](crate::EventTicketPassBuilder::save).
#[model(table = "mobile_pass_passes")]
pub struct MobilePass {
    /// The row's key.
    pub id: i64,
    /// The pass's serial number in Apple Wallet, and its object suffix in Google Wallet.
    pub serial_number: String,
    /// The kind of pass.
    pub pass_type: PassType,
    /// The event the ticket belongs to: the suffix of its Google Wallet class.
    pub event_id: String,
    /// What the ticket shows.
    pub content: EventTicket,
    #[serde(skip)]
    pub(crate) authentication_token: Encrypted<String>,
    /// When the pass was issued.
    pub created_at: Timestamp,
    /// When the pass last changed. Wallet devices ask for passes changed since a time.
    pub updated_at: Timestamp,
}

/// An Apple device that asked to be told when a pass changes, stored in
/// `mobile_pass_apple_registrations`.
#[model(table = "mobile_pass_apple_registrations")]
pub struct AppleMobilePassRegistration {
    /// The row's key.
    pub id: i64,
    /// The registered pass.
    pub mobile_pass_id: i64,
    /// The device's Wallet library identifier.
    pub device_library_identifier: String,
    #[serde(skip)]
    pub(crate) push_token: String,
    /// When the device registered.
    pub created_at: Timestamp,
    /// When the device last registered again.
    pub updated_at: Timestamp,
}
