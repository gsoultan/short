use kinetio_http::protobuf::Message;

/// The click totals that send a webhook.
pub const MILESTONES: [i64; 4] = [100, 1_000, 10_000, 100_000];

/// A URL told about click milestones.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Webhook {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// Where deliveries are sent.
    #[proto(2)]
    pub url: String,
    /// Whether its last message did not arrive.
    #[proto(3)]
    pub failing: bool,
    /// When it was made.
    #[proto(4)]
    pub created_at: i64,
}

/// Lists the account's webhooks.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ListWebhooks {}

/// The account's webhooks, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Webhooks {
    /// The webhooks.
    #[proto(1)]
    pub webhooks: Vec<Webhook>,
}

/// Adds a webhook.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct CreateWebhook {
    /// Where to send deliveries.
    #[proto(1)]
    pub url: String,
}

/// A new webhook with its signing secret, which is never shown again.
#[derive(Clone, Default, PartialEq, Message)]
pub struct CreatedWebhook {
    /// The webhook.
    #[proto(1)]
    pub webhook: Option<Webhook>,
    /// The key its messages are signed with.
    #[proto(2)]
    pub secret: String,
}

impl std::fmt::Debug for CreatedWebhook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedWebhook")
            .field("webhook", &self.webhook)
            .finish_non_exhaustive()
    }
}

/// Turns a webhook back on, within a day of turning it off.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RestoreWebhook {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

/// Turns a webhook off.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct DeleteWebhook {
    /// Which.
    #[proto(1)]
    pub id: i64,
}

/// Lists what was sent to the account's webhooks lately.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct ListDeliveries {}

/// One message to a webhook.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Delivery {
    /// Its id.
    #[proto(1)]
    pub id: i64,
    /// The link's address without its scheme; empty for a test.
    #[proto(2)]
    pub link: String,
    /// The milestone; 0 for a test.
    #[proto(3)]
    pub clicks: i64,
    /// `waiting`, `delivered` or `failed`.
    #[proto(4)]
    pub status: String,
    /// How often it was tried.
    #[proto(5)]
    pub attempts: i32,
    /// The last answer's HTTP status; 0 when there was none.
    #[proto(6)]
    pub response_status: i32,
    /// Why the last try failed.
    #[proto(7)]
    pub error: String,
    /// When it was made.
    #[proto(8)]
    pub created_at: i64,
    /// When it is tried next; 0 when it is not.
    #[proto(9)]
    pub next_at: i64,
    /// Where it is sent.
    #[proto(10)]
    pub url: String,
}

/// The account's last 50 deliveries, newest first.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct Deliveries {
    /// The deliveries.
    #[proto(1)]
    pub deliveries: Vec<Delivery>,
}

/// Sends a test message to a webhook.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct TestWebhook {
    /// Which webhook.
    #[proto(1)]
    pub webhook_id: i64,
}

/// Sends a failed delivery again.
#[derive(Clone, Debug, Default, PartialEq, Message)]
pub struct RetryDelivery {
    /// Which delivery.
    #[proto(1)]
    pub id: i64,
}
