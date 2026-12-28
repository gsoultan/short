use kakarot::middleware::Validate;
use kakarot::{Error, HttpRequest, Result, Schema};
use kinetio_http::json::{FromJson, ToJson};
use kinetio_http::protobuf::Message;

/// Reads the clicks of one link.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Message)]
pub struct GetStats {
    /// Which link.
    #[proto(1)]
    #[http(path = "id")]
    pub id: i64,
    /// How many days, ending today (UTC); 0 for 30.
    #[proto(2)]
    #[http(query = "days")]
    pub days: i32,
}

impl Validate for GetStats {
    fn validate(&self) -> Result<()> {
        if (0..=730).contains(&self.days) {
            return Ok(());
        }
        Err(Error::invalid(
            "invalid period",
            [("days", "must be 1 to 730")],
        ))
    }
}

/// Clicks on one day.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Day {
    /// The start of the day in UTC (Unix seconds).
    #[proto(1)]
    pub start: i64,
    /// Its clicks.
    #[proto(2)]
    pub clicks: i64,
}

/// How many clicks had one value, such as one country.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Share {
    /// The value; empty when it is not known.
    #[proto(1)]
    pub name: String,
    /// Its clicks.
    #[proto(2)]
    pub clicks: i64,
}

/// How many clicks went to one address of a link.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct TargetClicks {
    /// The target's id; 0 for the main address.
    #[proto(1)]
    pub target_id: i64,
    /// Its clicks.
    #[proto(2)]
    pub clicks: i64,
    /// Its different visitors.
    #[proto(3)]
    pub visitors: i64,
}

/// The clicks of one link over a period.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Stats {
    /// Clicks in the period.
    #[proto(1)]
    pub clicks: i64,
    /// Different visitors in the period.
    #[proto(2)]
    pub visitors: i64,
    /// Every day of the period, oldest first.
    #[proto(3)]
    pub days: Vec<Day>,
    /// Sites the clicks came from, most first.
    #[proto(4)]
    pub referrers: Vec<Share>,
    /// Country codes, most first.
    #[proto(5)]
    pub countries: Vec<Share>,
    /// `phone`, `tablet`, `computer` or empty, most first.
    #[proto(6)]
    pub devices: Vec<Share>,
    /// Browsers, most first.
    #[proto(7)]
    pub browsers: Vec<Share>,
    /// The link's addresses, most first.
    #[proto(8)]
    pub targets: Vec<TargetClicks>,
}

/// Reads the numbers above the list of links.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct GetOverview {}

/// The numbers above the list of links.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Overview {
    /// How many links there are.
    #[proto(1)]
    pub links: i64,
    /// Clicks in the last 30 days.
    #[proto(2)]
    pub clicks_30d: i64,
    /// The most clicked link's address without its scheme; empty when no
    /// link was clicked.
    #[proto(3)]
    pub top_link: String,
    /// How many links are blocked.
    #[proto(4)]
    pub blocked: i64,
}
