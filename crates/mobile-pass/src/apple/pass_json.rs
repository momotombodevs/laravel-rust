use laravel::time::ZonedDateTime;
use serde_json::{Map, Value, json};

use crate::ticket::EventTicket;

pub(crate) struct PassIdentity<'a> {
    pub(crate) team_id: &'a str,
    pub(crate) pass_type_id: &'a str,
    pub(crate) organization_name: &'a str,
    pub(crate) serial_number: &'a str,
}

pub(crate) struct WebService<'a> {
    pub(crate) url: &'a str,
    pub(crate) authentication_token: &'a str,
}

pub(crate) fn event_ticket_pass(
    ticket: &EventTicket,
    identity: &PassIdentity<'_>,
    web_service: Option<&WebService<'_>>,
) -> Value {
    let event = &ticket.event;
    let labels = &ticket.labels;
    let start = w3c(&event.start_date);

    let mut back_fields = Vec::new();
    if let Some(address) = &event.venue_address {
        back_fields
            .push(json!({ "key": "venue-address", "label": labels.venue, "value": address }));
    }

    let mut semantics = json!({
        "eventName": event.name,
        "eventStartDate": start,
        "venueName": event.venue_name,
        "attendeeName": ticket.attendee_name,
    });
    if let (Some(end), Value::Object(semantics)) = (&event.end_date, &mut semantics) {
        semantics.insert("eventEndDate".to_owned(), Value::String(w3c(end)));
    }

    let barcode_text = ticket
        .barcode
        .alt_text
        .as_deref()
        .unwrap_or(&ticket.barcode.message);

    let mut pass = json!({
        "formatVersion": 1,
        "passTypeIdentifier": identity.pass_type_id,
        "serialNumber": identity.serial_number,
        "teamIdentifier": identity.team_id,
        "organizationName": identity.organization_name,
        "description": format!("{}: {}", identity.organization_name, event.name),
        "relevantDate": start,
        "semantics": semantics,
        "barcodes": [{
            "format": "PKBarcodeFormatQR",
            "message": ticket.barcode.message,
            "messageEncoding": message_encoding(&ticket.barcode.message),
            "altText": barcode_text,
        }],
        "eventTicket": {
            "headerFields": [{
                "key": "date",
                "label": labels.date,
                "value": start,
                "dateStyle": "PKDateStyleMedium",
                "timeStyle": "PKDateStyleShort",
                "ignoresTimeZone": true,
                "changeMessage": labels.date_changed,
            }],
            "primaryFields": [{ "key": "event", "label": labels.event, "value": event.name }],
            "secondaryFields": [{
                "key": "venue",
                "label": labels.venue,
                "value": event.venue_name,
                "changeMessage": labels.venue_changed,
            }],
            "auxiliaryFields": [{ "key": "attendee", "label": labels.attendee, "value": ticket.attendee_name }],
            "backFields": back_fields,
        },
    });

    if let Value::Object(pass) = &mut pass {
        insert_colors(pass, ticket);
        if let Some(web_service) = web_service {
            pass.insert("webServiceURL".to_owned(), json!(web_service.url));
            pass.insert(
                "authenticationToken".to_owned(),
                json!(web_service.authentication_token),
            );
        }
    }
    pass
}

fn insert_colors(pass: &mut Map<String, Value>, ticket: &EventTicket) {
    let colors = &ticket.colors;
    for (key, color) in [
        ("backgroundColor", colors.background),
        ("foregroundColor", colors.foreground),
        ("labelColor", colors.label),
    ] {
        if let Some(color) = color {
            pass.insert(key.to_owned(), Value::String(color.css()));
        }
    }
}

pub(crate) fn w3c(date: &ZonedDateTime) -> String {
    date.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn message_encoding(message: &str) -> &'static str {
    if message
        .chars()
        .all(|character| u32::from(character) <= 0xFF)
    {
        "iso-8859-1"
    } else {
        "utf-8"
    }
}
