//! Who is calling: session cookies for the web app, API keys for the
//! rest.

use std::cell::RefCell;
use std::net::{IpAddr, Ipv4Addr};
use std::rc::Rc;
use std::sync::Arc;

use kakarot::grpcx::{self, Interceptor};
use kakarot::httpx::Layer;
use kakarot::{Code, Ctx, Error, Middleware, Next, Op, Result, auth};
use kinetio_http::{Method, Request};

use crate::domain::User;
use crate::service::{Call, Session};
use crate::usecase::{self, Core, SESSION_SECS};

/// Finds out who is calling.
#[derive(Clone)]
pub struct Callers {
    /// What the usecases work with.
    pub core: Arc<Core>,
    /// Whether to believe `X-Forwarded-For`.
    pub trust_proxy: bool,
}

/// The caller's address.
#[must_use]
pub fn client_ip(req: &Request<'_>, trust_proxy: bool) -> IpAddr {
    let forwarded = || {
        // The proxy adds the address it saw at the end; anything before
        // it came from the caller, who may lie.
        let named = |h: &kinetio_http::Header<'_>| h.name.eq_ignore_ascii_case("x-forwarded-for");
        let last = req.headers().iter().filter(named).last()?;
        std::str::from_utf8(last.value)
            .ok()?
            .rsplit(',')
            .next()?
            .trim()
            .parse()
            .ok()
    };
    let ip: Option<IpAddr> = if trust_proxy { forwarded() } else { None };
    ip.or_else(|| req.peer().map(|p| p.ip()))
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
        .to_canonical()
}

fn cookie_name(https: bool) -> &'static str {
    // Browsers accept the prefix only from this exact host, over HTTPS.
    if https {
        "__Host-short"
    } else {
        "short_session"
    }
}

fn cookie<'a>(req: &Request<'a>, name: &str) -> Option<&'a str> {
    let all = req.header("cookie")?;
    all.split(';')
        .find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('='))
}

/// Whether a request with a cookie was made by our own page. A browser
/// says so; one that says otherwise is another site using the visitor's
/// cookie.
fn is_ours(req: &Request<'_>) -> bool {
    req.method() == Method::Post
        && matches!(
            req.header("sec-fetch-site"),
            None | Some("same-origin" | "none")
        )
}

fn bearer<'a>(req: &Request<'a>) -> Option<&'a str> {
    let h = req.header("authorization")?;
    let (scheme, token) = h.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

impl Callers {
    async fn by_key(&self, key: &str) -> Result<User> {
        let (core, key) = (self.core.clone(), key.to_owned());
        kinetio::spawn_blocking(move || usecase::user_of_key(&core, &key))
            .await?
            .ok_or_else(|| Error::new(Code::UNAUTHORIZED, "That API key doesn\u{2019}t work."))
    }

    /// For the REST API: only keys count, so another site cannot use a
    /// visitor's session.
    #[must_use]
    pub fn rest(&self) -> Layer {
        let me = self.clone();
        Layer::intercept(async move |ctx: Ctx, req: &Request<'_>| {
            if !req.path().starts_with("/api/v1/") {
                return Ok(ctx);
            }
            let ctx = ctx.with_value(Call {
                ip: client_ip(req, me.trust_proxy),
                token: None,
                is_rest: true,
                by_key: true,
                session: RefCell::new(None),
            });
            match bearer(req) {
                Some(key) => Ok(auth::with(&ctx, me.by_key(key).await?)),
                None => Ok(ctx),
            }
        })
    }

    /// For Connect and gRPC: the web app's session, or a key.
    #[must_use]
    pub fn rpc(&self) -> Interceptor {
        let me = Rc::new(self.clone());
        Interceptor::new(async move |ctx: Ctx, req: &Request<'_>| {
            let token = cookie(req, cookie_name(me.core.site.https)).filter(|_| is_ours(req));
            let mut call = Call {
                ip: client_ip(req, me.trust_proxy),
                token: token.map(str::to_owned),
                is_rest: false,
                by_key: bearer(req).is_some(),
                session: RefCell::new(None),
            };
            let mut user = None;
            if let Some(key) = bearer(req) {
                user = Some(me.by_key(key).await?);
            } else if let Some(token) = call.token.clone() {
                let core = me.core.clone();
                let found = kinetio::spawn_blocking(move || {
                    Ok::<_, Error>((usecase::session(&core, &token)?, token))
                })
                .await?;
                if let (Some((u, extended)), token) = found {
                    if extended {
                        call.session = RefCell::new(Some(Session::Start(token)));
                    }
                    user = Some(u);
                }
            }
            let ctx = ctx.with_value(call);
            Ok(match user {
                Some(u) => auth::with(&ctx, u),
                None => ctx,
            })
        })
    }
}

/// Puts the session cookie a call asked for into its answer.
#[must_use]
pub fn cookies(https: bool) -> Middleware {
    Middleware::new(async move |ctx: Ctx, _: Op, next: Next| {
        let result = next.run(ctx.clone()).await;
        let change = ctx
            .value::<Call>()
            .and_then(|c| c.session.borrow_mut().take());
        let (value, age) = match change {
            Some(Session::Start(token)) => (token, SESSION_SECS),
            Some(Session::End) => (String::new(), 0),
            None => return result,
        };
        let (name, secure) = (cookie_name(https), if https { "; Secure" } else { "" });
        let cookie =
            format!("{name}={value}; Path=/; Max-Age={age}; HttpOnly; SameSite=Lax{secure}");
        grpcx::add_header(&ctx, "set-cookie", &cookie);
        result
    })
}
