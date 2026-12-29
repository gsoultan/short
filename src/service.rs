//! The API: one contract, from which the browser's Connect calls, gRPC
//! and the REST API are all generated.

use std::cell::RefCell;
use std::net::IpAddr;
use std::rc::Rc;
use std::sync::Arc;

use kakarot::{Code, Ctx, Error, Result, auth};
use kinetio::sync::Semaphore;

use crate::domain::{
    Account, AddDomain, AddUser, AddedUser, ApiKeys, ChangePassword, CheckDomain, CheckSetup,
    CheckVersion, CreateApiKey, CreateWebhook, CreatedApiKey, CreatedWebhook, DeleteLink,
    DeleteWebhook, Deliveries, Domain, Domains, Done, FindLink, FinishSetup, GetAccount, GetLink,
    GetMetrics, GetOverview, GetQrCode, GetSafety, GetServer, GetSite, GetStats, GetVersion,
    ImportLinks, Imported, InstallVersion, Link, LinkPage, ListApiKeys, ListDeliveries,
    ListDomains, ListLinks, ListUsers, ListWebhooks, Metrics, NewPassword, Overview, Permission,
    QrCode, RemoveDomain, RemoveUser, ResetPassword, RestoreApiKey, RestoreLink, RestoreUser,
    RestoreWebhook, RetryDelivery, ReviewLink, ReviewedLink, RevokeApiKey, SafetyInfo, ServerInfo,
    SetAutoUpdate, SetSite, ShortenLink, SignIn, SignOut, SignUp, SiteInfo, Stats, SuspendAccount,
    TestWebhook, UpdateLink, UpdateServer, UpdateSettings, UpdateUser, User, UserInfo, UserPage,
    VersionInfo, Webhooks,
};
use crate::limits::Limits;
use crate::usecase::ports::Ask;
use crate::usecase::{self, Core};
use crate::webhooks::Waker;

/// The contract.
#[kakarot::service("short")]
pub trait ShortService {
    /// What the app needs to know before anyone signs in.
    #[grpc]
    async fn get_site(&self, ctx: Ctx, input: GetSite) -> Result<SiteInfo>;

    /// Check the code from a new server's log.
    #[grpc]
    async fn check_setup(&self, ctx: Ctx, input: CheckSetup) -> Result<ServerInfo>;
    /// Set a new server up: make the admin's account and sign in.
    #[grpc]
    async fn finish_setup(&self, ctx: Ctx, input: FinishSetup) -> Result<Account>;
    /// Read the server's settings.
    #[grpc]
    async fn get_server(&self, ctx: Ctx, input: GetServer) -> Result<ServerInfo>;
    /// Change who may use the server.
    #[grpc]
    async fn update_server(&self, ctx: Ctx, input: UpdateServer) -> Result<ServerInfo>;

    /// Read which version runs, and whether there is a newer one.
    #[grpc]
    async fn get_version(&self, ctx: Ctx, input: GetVersion) -> Result<VersionInfo>;
    /// Look for a newer version now.
    #[grpc]
    async fn check_version(&self, ctx: Ctx, input: CheckVersion) -> Result<VersionInfo>;
    /// Install the newest version and start the server again.
    #[grpc]
    async fn install_version(&self, ctx: Ctx, input: InstallVersion) -> Result<VersionInfo>;
    /// Choose whether new versions are installed without asking.
    #[grpc]
    async fn set_auto_update(&self, ctx: Ctx, input: SetAutoUpdate) -> Result<VersionInfo>;

    /// Read what the server uses of its machine, in the last five minutes
    /// or since the last sample you have.
    #[http("GET /api/v1/metrics")]
    #[grpc]
    async fn get_metrics(&self, ctx: Ctx, input: GetMetrics) -> Result<Metrics>;

    /// Read what keeps the server's links safe.
    #[grpc]
    async fn get_safety(&self, ctx: Ctx, input: GetSafety) -> Result<SafetyInfo>;
    /// Find any link of the server by its short address.
    #[grpc]
    async fn find_link(&self, ctx: Ctx, input: FindLink) -> Result<ReviewedLink>;
    /// Block a link or let it go, and drop its reports.
    #[grpc]
    async fn review_link(&self, ctx: Ctx, input: ReviewLink) -> Result<Done>;
    /// Suspend an account with all its links, or let it back.
    #[grpc]
    async fn suspend_account(&self, ctx: Ctx, input: SuspendAccount) -> Result<Done>;
    /// Block or allow links to a site.
    #[grpc]
    async fn set_site(&self, ctx: Ctx, input: SetSite) -> Result<Done>;

    /// List the server's users, administrators first.
    #[http("GET /api/v1/users")]
    #[grpc]
    async fn list_users(&self, ctx: Ctx, input: ListUsers) -> Result<UserPage>;
    /// Add someone, with a password that is shown once.
    #[http("POST /api/v1/users")]
    #[grpc]
    async fn add_user(&self, ctx: Ctx, input: AddUser) -> Result<AddedUser>;
    /// Change someone's role.
    #[http("PATCH /api/v1/users/{id}")]
    #[grpc]
    async fn update_user(&self, ctx: Ctx, input: UpdateUser) -> Result<UserInfo>;
    /// Remove someone. The team keeps their links.
    #[http("DELETE /api/v1/users/{id}")]
    #[grpc]
    async fn remove_user(&self, ctx: Ctx, input: RemoveUser) -> Result<Done>;
    /// Bring back someone removed less than a day ago.
    #[http("POST /api/v1/users/{id}/restore")]
    #[grpc]
    async fn restore_user(&self, ctx: Ctx, input: RestoreUser) -> Result<Done>;
    /// Give someone a new password, shown once, and sign them out.
    #[http("POST /api/v1/users/{id}/password")]
    #[grpc]
    async fn reset_password(&self, ctx: Ctx, input: ResetPassword) -> Result<NewPassword>;

    /// Create an account and sign in.
    #[grpc]
    async fn sign_up(&self, ctx: Ctx, input: SignUp) -> Result<Account>;
    /// Sign in.
    #[grpc]
    async fn sign_in(&self, ctx: Ctx, input: SignIn) -> Result<Account>;
    /// Sign out.
    #[grpc]
    async fn sign_out(&self, ctx: Ctx, input: SignOut) -> Result<Done>;
    /// Read the signed-in account.
    #[grpc]
    async fn get_account(&self, ctx: Ctx, input: GetAccount) -> Result<Account>;
    /// Change the account's password, and sign out everywhere else.
    #[grpc]
    async fn change_password(&self, ctx: Ctx, input: ChangePassword) -> Result<Done>;
    /// Change the account's settings.
    #[grpc]
    async fn update_settings(&self, ctx: Ctx, input: UpdateSettings) -> Result<Account>;

    /// Make a short link.
    #[http("POST /api/v1/links")]
    #[grpc]
    async fn shorten_link(&self, ctx: Ctx, input: ShortenLink) -> Result<Link>;
    /// List your links, newest or most clicked first.
    #[http("GET /api/v1/links")]
    #[grpc]
    async fn list_links(&self, ctx: Ctx, input: ListLinks) -> Result<LinkPage>;
    /// Read a link.
    #[http("GET /api/v1/links/{id}")]
    #[grpc]
    async fn get_link(&self, ctx: Ctx, input: GetLink) -> Result<Link>;
    /// Change a link. Only the fields that are sent change.
    #[http("PATCH /api/v1/links/{id}")]
    #[grpc]
    async fn update_link(&self, ctx: Ctx, input: UpdateLink) -> Result<Link>;
    /// Delete a link.
    #[http("DELETE /api/v1/links/{id}")]
    #[grpc]
    async fn delete_link(&self, ctx: Ctx, input: DeleteLink) -> Result<Done>;
    /// Bring back a link deleted less than a day ago.
    #[grpc]
    async fn restore_link(&self, ctx: Ctx, input: RestoreLink) -> Result<Done>;
    /// Make up to 200 links at once.
    #[http("POST /api/v1/links/import")]
    #[grpc]
    async fn import_links(&self, ctx: Ctx, input: ImportLinks) -> Result<Imported>;
    /// Read a link's clicks.
    #[http("GET /api/v1/links/{id}/stats")]
    #[grpc]
    async fn get_stats(&self, ctx: Ctx, input: GetStats) -> Result<Stats>;
    /// Read the numbers above the list of links.
    #[grpc]
    async fn get_overview(&self, ctx: Ctx, input: GetOverview) -> Result<Overview>;
    /// Draw a short link's QR code.
    #[http("GET /api/v1/qr")]
    #[grpc]
    async fn get_qr_code(&self, ctx: Ctx, input: GetQrCode) -> Result<QrCode>;

    /// List the account's API keys.
    #[grpc]
    async fn list_api_keys(&self, ctx: Ctx, input: ListApiKeys) -> Result<ApiKeys>;
    /// Make an API key.
    #[grpc]
    async fn create_api_key(&self, ctx: Ctx, input: CreateApiKey) -> Result<CreatedApiKey>;
    /// Turn an API key off.
    #[grpc]
    async fn revoke_api_key(&self, ctx: Ctx, input: RevokeApiKey) -> Result<Done>;
    /// Turn an API key back on.
    #[grpc]
    async fn restore_api_key(&self, ctx: Ctx, input: RestoreApiKey) -> Result<Done>;

    /// List the account's domains.
    #[grpc]
    async fn list_domains(&self, ctx: Ctx, input: ListDomains) -> Result<Domains>;
    /// Add a domain.
    #[grpc]
    async fn add_domain(&self, ctx: Ctx, input: AddDomain) -> Result<Domain>;
    /// Look for a domain's DNS record.
    #[grpc]
    async fn check_domain(&self, ctx: Ctx, input: CheckDomain) -> Result<Domain>;
    /// Remove a domain.
    #[grpc]
    async fn remove_domain(&self, ctx: Ctx, input: RemoveDomain) -> Result<Done>;

    /// List the account's webhooks.
    #[grpc]
    async fn list_webhooks(&self, ctx: Ctx, input: ListWebhooks) -> Result<Webhooks>;
    /// Add a webhook.
    #[grpc]
    async fn create_webhook(&self, ctx: Ctx, input: CreateWebhook) -> Result<CreatedWebhook>;
    /// Turn a webhook off.
    #[grpc]
    async fn delete_webhook(&self, ctx: Ctx, input: DeleteWebhook) -> Result<Done>;
    /// Turn a webhook back on.
    #[grpc]
    async fn restore_webhook(&self, ctx: Ctx, input: RestoreWebhook) -> Result<Done>;
    /// List what was sent lately.
    #[grpc]
    async fn list_deliveries(&self, ctx: Ctx, input: ListDeliveries) -> Result<Deliveries>;
    /// Send a test message.
    #[grpc]
    async fn test_webhook(&self, ctx: Ctx, input: TestWebhook) -> Result<Done>;
    /// Send a failed message again.
    #[grpc]
    async fn retry_delivery(&self, ctx: Ctx, input: RetryDelivery) -> Result<Done>;
}

/// What a call may do to the caller's session cookie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Session {
    /// Set it to this token.
    Start(String),
    /// Remove it.
    End,
}

/// What the transports know about a call, carried in the context.
#[derive(Debug)]
pub struct Call {
    /// Where it came from.
    pub ip: IpAddr,
    /// The session token it brought.
    pub token: Option<String>,
    /// Whether it came through the REST API, which always needs a key.
    pub is_rest: bool,
    /// What to do with the session cookie in the answer.
    pub session: RefCell<Option<Session>>,
}

fn call(ctx: &Ctx) -> Result<&Call> {
    ctx.value::<Call>()
        .ok_or_else(|| Error::internal_msg("the call has no Call"))
}

/// The caller, whatever a key they use is for.
fn anyone(ctx: &Ctx) -> Result<User> {
    let user = auth::from::<User>(ctx).cloned();
    user.ok_or_else(|| {
        let m = match call(ctx) {
            Ok(c) if c.is_rest => "Send an API key as \"Authorization: Bearer sk_\u{2026}\".",
            _ => "Sign in to do that.",
        };
        Error::new(Code::UNAUTHORIZED, m)
    })
}

/// The caller, who must have signed in or use a key that is for this.
/// What the account may do is for the usecase to check.
fn allowed(ctx: &Ctx, permission: Permission) -> Result<User> {
    let user = anyone(ctx)?;
    if user.key.as_ref().is_none_or(|k| k.contains(&permission)) {
        return Ok(user);
    }
    let m = format!(
        "This API key isn\u{2019}t for {}. Make one that is in the app.",
        permission.name()
    );
    Err(Error::new(Code::FORBIDDEN, m))
}

/// The caller, for something with links.
fn user(ctx: &Ctx) -> Result<User> {
    allowed(ctx, Permission::Links)
}

/// The caller, who must have signed in: what no key is for, so that a
/// leaked one cannot take the account over or outlive its removal.
fn person(ctx: &Ctx) -> Result<User> {
    let user = anyone(ctx)?;
    if user.key.is_some() {
        let m = "An API key can\u{2019}t do that. Do it in the app.";
        return Err(Error::new(Code::FORBIDDEN, m));
    }
    Ok(user)
}

/// The service: the usecases, each on a blocking thread.
pub struct Short {
    /// What the usecases work with.
    pub core: Arc<Core>,
    /// How often callers may do things.
    pub limits: Arc<Limits>,
    /// Whether countries are known, for the app.
    pub knows_countries: bool,
    /// Password hashes this core may compute at once. Each takes 19 MB
    /// and most of a CPU for some milliseconds.
    pub hashing: Rc<Semaphore>,
    /// Wakes the thread that sends webhooks.
    pub webhooks: Waker,
}

impl Short {
    async fn run<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Core) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let core = self.core.clone();
        kinetio::spawn_blocking(move || f(&core)).await
    }

    /// [`Short::run`] for work that hashes a password.
    async fn run_hashing<T: Send + 'static>(
        &self,
        f: impl FnOnce(&Core) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let _permit = self.hashing.acquire().await;
        self.run(f).await
    }

    /// [`Short::run_hashing`] when `hashes`, so that nothing else waits
    /// for passwords.
    async fn run_with<T: Send + 'static>(
        &self,
        hashes: bool,
        f: impl FnOnce(&Core) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        if hashes {
            self.run_hashing(f).await
        } else {
            self.run(f).await
        }
    }

    /// The person changing their account, which counts towards a limit.
    fn changer(&self, ctx: &Ctx) -> Result<User> {
        let user = person(ctx)?;
        self.limits.change(user.id)?;
        Ok(user)
    }

    /// The same for a person or key changing the server's users.
    fn user_changer(&self, ctx: &Ctx) -> Result<User> {
        let user = allowed(ctx, Permission::Users)?;
        self.limits.change(user.id)?;
        Ok(user)
    }
}

fn is_set(password: &Option<String>) -> bool {
    password.as_ref().is_some_and(|p| !p.is_empty())
}

fn start(ctx: &Ctx, token: String) -> Result<()> {
    *call(ctx)?.session.borrow_mut() = Some(Session::Start(token));
    Ok(())
}

impl ShortService for Short {
    async fn get_site(&self, _: Ctx, _: GetSite) -> Result<SiteInfo> {
        let (site, rules) = (&self.core.site, self.core.access.rules());
        Ok(SiteInfo {
            host: site.host.clone(),
            allow_sign_up: rules.sign_up,
            knows_countries: self.knows_countries,
            needs_setup: self.core.access.needs_setup(),
            version: crate::VERSION.into(),
        })
    }

    async fn check_setup(&self, ctx: Ctx, input: CheckSetup) -> Result<ServerInfo> {
        self.limits.setup(call(&ctx)?.ip)?;
        self.run(move |c| usecase::check_setup(c, &input.code))
            .await
    }

    async fn finish_setup(&self, ctx: Ctx, input: FinishSetup) -> Result<Account> {
        let ip = call(&ctx)?.ip;
        self.limits.setup(ip)?;
        let (account, token) = self
            .run_hashing(move |c| usecase::finish_setup(c, &input))
            .await?;
        self.limits.signed_in(&account.email, ip);
        start(&ctx, token)?;
        Ok(account)
    }

    async fn get_server(&self, ctx: Ctx, _: GetServer) -> Result<ServerInfo> {
        let user = person(&ctx)?;
        self.run(move |c| usecase::get_server(c, &user)).await
    }

    async fn update_server(&self, ctx: Ctx, input: UpdateServer) -> Result<ServerInfo> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::update_server(c, &user, &input))
            .await
    }

    async fn get_version(&self, ctx: Ctx, _: GetVersion) -> Result<VersionInfo> {
        let user = person(&ctx)?;
        self.run(move |c| usecase::get_version(c, &user)).await
    }

    async fn check_version(&self, ctx: Ctx, _: CheckVersion) -> Result<VersionInfo> {
        let user = person(&ctx)?;
        self.limits.outside(user.id)?;
        self.run(move |c| usecase::check_version(c, &user)).await
    }

    async fn install_version(&self, ctx: Ctx, _: InstallVersion) -> Result<VersionInfo> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::install_version(c, &user)).await
    }

    async fn set_auto_update(&self, ctx: Ctx, input: SetAutoUpdate) -> Result<VersionInfo> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::set_auto_update(c, &user, input.on))
            .await
    }

    async fn get_metrics(&self, ctx: Ctx, input: GetMetrics) -> Result<Metrics> {
        let user = allowed(&ctx, Permission::Metrics)?;
        self.run(move |c| usecase::get_metrics(c, &user, input.after))
            .await
    }

    async fn get_safety(&self, ctx: Ctx, _: GetSafety) -> Result<SafetyInfo> {
        let user = person(&ctx)?;
        self.run(move |c| usecase::get_safety(c, &user)).await
    }

    async fn find_link(&self, ctx: Ctx, input: FindLink) -> Result<ReviewedLink> {
        let user = person(&ctx)?;
        self.run(move |c| usecase::find_link(c, &user, &input))
            .await
    }

    async fn review_link(&self, ctx: Ctx, input: ReviewLink) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::review_link(c, &user, &input))
            .await?;
        Ok(Done {})
    }

    async fn suspend_account(&self, ctx: Ctx, input: SuspendAccount) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::suspend_account(c, &user, &input))
            .await?;
        Ok(Done {})
    }

    async fn set_site(&self, ctx: Ctx, input: SetSite) -> Result<Done> {
        let user = self.changer(&ctx)?;
        // Without a rule, only the outside service may know that a link
        // it blocked is good again.
        let ask = if input.rule.is_empty() {
            Ask::Patient
        } else {
            Ask::Lists
        };
        self.run(move |c| usecase::set_site(c, &user, &input))
            .await?;
        // With many links this takes longer than a call may.
        let core = self.core.clone();
        kinetio::spawn(async move {
            let done = kinetio::spawn_blocking(move || usecase::scan(&core, ask)).await;
            if let Err(e) = done {
                eprintln!("scan after a new rule: {e}");
            }
        });
        Ok(Done {})
    }

    async fn list_users(&self, ctx: Ctx, input: ListUsers) -> Result<UserPage> {
        let user = allowed(&ctx, Permission::Users)?;
        self.run(move |c| usecase::list_users(c, &user, &input))
            .await
    }

    async fn add_user(&self, ctx: Ctx, input: AddUser) -> Result<AddedUser> {
        let user = self.user_changer(&ctx)?;
        self.run_hashing(move |c| usecase::add_user(c, &user, &input))
            .await
    }

    async fn update_user(&self, ctx: Ctx, input: UpdateUser) -> Result<UserInfo> {
        let user = self.user_changer(&ctx)?;
        self.run(move |c| usecase::update_user(c, &user, &input))
            .await
    }

    async fn remove_user(&self, ctx: Ctx, input: RemoveUser) -> Result<Done> {
        let user = self.user_changer(&ctx)?;
        self.run(move |c| usecase::remove_user(c, &user, input.id))
            .await?;
        Ok(Done {})
    }

    async fn restore_user(&self, ctx: Ctx, input: RestoreUser) -> Result<Done> {
        let user = self.user_changer(&ctx)?;
        self.run(move |c| usecase::restore_user(c, &user, input.id))
            .await?;
        Ok(Done {})
    }

    async fn reset_password(&self, ctx: Ctx, input: ResetPassword) -> Result<NewPassword> {
        let user = self.user_changer(&ctx)?;
        let (email, made) = self
            .run_hashing(move |c| usecase::reset_password(c, &user, input.id))
            .await?;
        // Wrong guesses at the old one do not keep them out.
        self.limits.guessed_right(&email);
        Ok(made)
    }

    async fn sign_up(&self, ctx: Ctx, input: SignUp) -> Result<Account> {
        if !self.core.access.rules().sign_up {
            let m = "This server isn\u{2019}t taking new accounts.";
            return Err(Error::new(Code::FORBIDDEN, m));
        }
        self.limits.sign_up(call(&ctx)?.ip)?;
        let (account, token) = self
            .run_hashing(move |c| usecase::sign_up(c, &input))
            .await?;
        self.limits.signed_in(&account.email, call(&ctx)?.ip);
        start(&ctx, token)?;
        Ok(account)
    }

    async fn sign_in(&self, ctx: Ctx, input: SignIn) -> Result<Account> {
        let ip = call(&ctx)?.ip;
        self.limits.sign_in(ip)?;
        let email = input.email.clone();
        if !self.limits.is_usual(&email, ip) {
            self.limits.guess(&email)?;
        }
        let (account, token) = self
            .run_hashing(move |c| usecase::sign_in(c, &input))
            .await?;
        self.limits.guessed_right(&email);
        self.limits.signed_in(&email, ip);
        start(&ctx, token)?;
        Ok(account)
    }

    async fn sign_out(&self, ctx: Ctx, _: SignOut) -> Result<Done> {
        let call = call(&ctx)?;
        if let Some(token) = call.token.clone() {
            self.run(move |c| usecase::sign_out(c, &token)).await?;
        }
        *call.session.borrow_mut() = Some(Session::End);
        Ok(Done {})
    }

    async fn get_account(&self, ctx: Ctx, _: GetAccount) -> Result<Account> {
        let user = anyone(&ctx)?;
        self.run(move |c| usecase::get_account(c, &user)).await
    }

    async fn change_password(&self, ctx: Ctx, input: ChangePassword) -> Result<Done> {
        let user = self.changer(&ctx)?;
        let token = call(&ctx)?.token.clone().unwrap_or_default();
        // Counted apart from signing in, so that strangers guessing there
        // cannot keep the owner from changing it.
        let name = format!("change {}", user.id);
        self.limits.guess(&name)?;
        self.run_hashing(move |c| usecase::change_password(c, &user, &token, &input))
            .await?;
        self.limits.guessed_right(&name);
        Ok(Done {})
    }

    async fn update_settings(&self, ctx: Ctx, input: UpdateSettings) -> Result<Account> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::update_settings(c, &user, &input))
            .await
    }

    async fn shorten_link(&self, ctx: Ctx, input: ShortenLink) -> Result<Link> {
        let user = user(&ctx)?;
        self.limits.create(user.id, 1)?;
        let hashes = is_set(&input.password);
        self.limits.hashes(user.id, usize::from(hashes))?;
        self.run_with(hashes, move |c| usecase::shorten(c, &user, input))
            .await
    }

    async fn list_links(&self, ctx: Ctx, input: ListLinks) -> Result<LinkPage> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::list_links(c, &user, &input))
            .await
    }

    async fn get_link(&self, ctx: Ctx, input: GetLink) -> Result<Link> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::get_link(c, &user, input.id))
            .await
    }

    async fn update_link(&self, ctx: Ctx, input: UpdateLink) -> Result<Link> {
        let user = user(&ctx)?;
        self.limits.create(user.id, 1)?;
        let hashes = is_set(&input.password);
        self.limits.hashes(user.id, usize::from(hashes))?;
        self.run_with(hashes, move |c| usecase::update_link(c, &user, input))
            .await
    }

    async fn delete_link(&self, ctx: Ctx, input: DeleteLink) -> Result<Done> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::set_deleted(c, &user, input.id, true))
            .await?;
        Ok(Done {})
    }

    async fn restore_link(&self, ctx: Ctx, input: RestoreLink) -> Result<Done> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::set_deleted(c, &user, input.id, false))
            .await?;
        Ok(Done {})
    }

    async fn import_links(&self, ctx: Ctx, input: ImportLinks) -> Result<Imported> {
        let user = user(&ctx)?;
        self.limits.create(user.id, input.links.len().max(1))?;
        let hashes = input.links.iter().filter(|l| is_set(&l.password)).count();
        self.limits.hashes(user.id, hashes)?;
        self.run_with(hashes > 0, move |c| usecase::import(c, &user, input))
            .await
    }

    async fn get_stats(&self, ctx: Ctx, input: GetStats) -> Result<Stats> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::stats(c, &user, &input)).await
    }

    async fn get_overview(&self, ctx: Ctx, _: GetOverview) -> Result<Overview> {
        let user = user(&ctx)?;
        self.run(move |c| usecase::overview(c, &user)).await
    }

    async fn get_qr_code(&self, _: Ctx, input: GetQrCode) -> Result<QrCode> {
        self.run(move |c| usecase::qr_code(c, &input)).await
    }

    async fn list_api_keys(&self, ctx: Ctx, _: ListApiKeys) -> Result<ApiKeys> {
        let user = person(&ctx)?;
        let keys = self.run(move |c| usecase::list_keys(c, &user)).await?;
        Ok(ApiKeys { keys })
    }

    async fn create_api_key(&self, ctx: Ctx, input: CreateApiKey) -> Result<CreatedApiKey> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::create_key(c, &user, &input))
            .await
    }

    async fn revoke_api_key(&self, ctx: Ctx, input: RevokeApiKey) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::set_key_revoked(c, &user, input.id, true))
            .await?;
        Ok(Done {})
    }

    async fn restore_api_key(&self, ctx: Ctx, input: RestoreApiKey) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::set_key_revoked(c, &user, input.id, false))
            .await?;
        Ok(Done {})
    }

    async fn list_domains(&self, ctx: Ctx, _: ListDomains) -> Result<Domains> {
        let user = user(&ctx)?;
        let domains = self.run(move |c| usecase::list_domains(c, &user)).await?;
        Ok(Domains { domains })
    }

    async fn add_domain(&self, ctx: Ctx, input: AddDomain) -> Result<Domain> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::add_domain(c, &user, &input))
            .await
    }

    async fn check_domain(&self, ctx: Ctx, input: CheckDomain) -> Result<Domain> {
        let user = person(&ctx)?;
        self.limits.outside(user.id)?;
        self.run(move |c| usecase::check_domain(c, &user, input.id))
            .await
    }

    async fn remove_domain(&self, ctx: Ctx, input: RemoveDomain) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::remove_domain(c, &user, input.id))
            .await?;
        Ok(Done {})
    }

    async fn list_webhooks(&self, ctx: Ctx, _: ListWebhooks) -> Result<Webhooks> {
        let user = person(&ctx)?;
        let webhooks = self.run(move |c| usecase::list_hooks(c, &user)).await?;
        Ok(Webhooks { webhooks })
    }

    async fn create_webhook(&self, ctx: Ctx, input: CreateWebhook) -> Result<CreatedWebhook> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::create_hook(c, &user, &input))
            .await
    }

    async fn delete_webhook(&self, ctx: Ctx, input: DeleteWebhook) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::set_hook_off(c, &user, input.id, true))
            .await?;
        Ok(Done {})
    }

    async fn restore_webhook(&self, ctx: Ctx, input: RestoreWebhook) -> Result<Done> {
        let user = self.changer(&ctx)?;
        self.run(move |c| usecase::set_hook_off(c, &user, input.id, false))
            .await?;
        Ok(Done {})
    }

    async fn list_deliveries(&self, ctx: Ctx, _: ListDeliveries) -> Result<Deliveries> {
        let user = person(&ctx)?;
        let deliveries = self
            .run(move |c| usecase::list_deliveries(c, &user))
            .await?;
        Ok(Deliveries { deliveries })
    }

    async fn test_webhook(&self, ctx: Ctx, input: TestWebhook) -> Result<Done> {
        let user = person(&ctx)?;
        self.limits.outside(user.id)?;
        self.run(move |c| usecase::test_hook(c, &user, input.webhook_id))
            .await?;
        self.webhooks.wake();
        Ok(Done {})
    }

    async fn retry_delivery(&self, ctx: Ctx, input: RetryDelivery) -> Result<Done> {
        let user = person(&ctx)?;
        self.limits.outside(user.id)?;
        self.run(move |c| usecase::retry_delivery(c, &user, input.id))
            .await?;
        self.webhooks.wake();
        Ok(Done {})
    }
}
