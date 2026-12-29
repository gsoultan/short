use kakarot::{HttpRequest, Schema};
use kinetio_http::json::{FromJson, ToJson};
use kinetio_http::protobuf::Message;

/// Reads what the server uses of its machine. Only for admins.
#[derive(Clone, Debug, Default, PartialEq, HttpRequest, Schema, Message)]
pub struct GetMetrics {
    /// Leaves out the samples up to this one's `at`; 0 for none.
    #[proto(1)]
    #[http(query = "after")]
    pub after: i64,
}

/// What the server used during one interval. What this system does not
/// tell is missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Sample {
    /// When it ended, in milliseconds since the Unix epoch.
    #[proto(1)]
    pub at: i64,
    /// Visits to short links a second.
    #[proto(2)]
    pub visits: f64,
    /// The server's share of all cores, in percent.
    #[proto(3)]
    pub cpu: Option<f64>,
    /// The whole machine's, in percent.
    #[proto(4)]
    pub machine_cpu: Option<f64>,
    /// Bytes of memory the server has.
    #[proto(5)]
    pub memory: Option<i64>,
    /// Bytes of memory in use on the whole machine.
    #[proto(6)]
    pub machine_memory: Option<i64>,
}

/// What the server uses of its machine.
#[derive(Clone, Debug, Default, PartialEq, ToJson, FromJson, Schema, Message)]
pub struct Metrics {
    /// The last five minutes, oldest first.
    #[proto(1)]
    pub samples: Vec<Sample>,
    /// Milliseconds from one sample to the next.
    #[proto(2)]
    pub interval_ms: i32,
    /// When the server started, in seconds since the Unix epoch.
    #[proto(3)]
    pub started_at: i64,
    /// The cores the server may use.
    #[proto(4)]
    pub cores: i32,
    /// Bytes of memory the machine has.
    #[proto(5)]
    pub memory_total: Option<i64>,
    /// Bytes free on the disk with the data.
    #[proto(6)]
    pub disk_free: Option<i64>,
    /// Bytes that disk holds.
    #[proto(7)]
    pub disk_total: Option<i64>,
    /// Bytes of the database with links and accounts.
    #[proto(8)]
    pub database_bytes: i64,
    /// Bytes of the click history's files.
    #[proto(9)]
    pub history_bytes: i64,
    /// Clicks not stored since the start, because the disk was too slow.
    #[proto(10)]
    pub clicks_dropped: i64,
}
