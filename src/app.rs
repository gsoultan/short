//! The wiring: the only place that knows every layer.

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kakarot::grpcx;
use kakarot::httpx::{self, Layer, Router};
use kakarot::middleware::{self, load_shed};
use kakarot::{App, Ctx, Error, Job, Logger, Middleware, Result};
use kinetio::sync::Semaphore;
use kinetio_http::grpc::Routes as RpcRoutes;
use kinetio_http::{Request, Response, StatusCode};

use crate::clicks_worker::ClickQueue;
use crate::config::Config;
use crate::data::DataFolder;
use crate::data::clicks::Clicks;
use crate::data::dns::TxtClient;
use crate::data::geo::Geo;
use crate::data::releases::GitHub;
use crate::data::routes::Routes;
use crate::data::safety::{Blocklists, Sources};
use crate::data::store::Db;
use crate::domain::now;
use crate::http::redirect::{self, Redirects};
use crate::http::session::{Callers, cookies};
use crate::http::{pages, ui};
use crate::limits::Limits;
use crate::metrics::{Gauges, Sampler};
use crate::service::{Short, ShortEndpoints};
use crate::telemetry;
use crate::usecase::ports::{Ask, Store};
use crate::usecase::{Access, Core, follow_releases, load_sites, scan};
use crate::webhooks::Webhooks;

/// The largest request: an import of 200 long addresses.
const MAX_BODY: usize = 2 << 20;
/// Password hashes each core may compute at once.
const HASHES: usize = 2;
/// How long one call may take. Safe Browsing and DNS have shorter limits
/// of their own.
const TIMEOUT: Duration = Duration::from_secs(20);

/// How long an idle connection stays open: longer than proxies keep theirs
/// (cloudflared 90 seconds, Caddy 2 minutes), so that none sends a request
/// on a connection that is just closing, which the visitor sees as a 502.
const KEEP_ALIVE: Duration = Duration::from_secs(150);

/// Everything the cores share; one for the process.
pub struct Shared {
    config: Config,
    core: Arc<Core>,
    db: Arc<Db>,
    routes: Arc<Routes>,
    safety: Arc<Blocklists>,
    geo: Arc<Geo>,
    limits: Arc<Limits>,
    queue: Arc<ClickQueue>,
    webhooks: Webhooks,
    sampler: Arc<Sampler>,
}

impl Shared {
    /// Open the data and start the workers.
    ///
    /// # Errors
    /// When a file in the configuration or the data folder cannot be
    /// used.
    pub fn open(config: Config) -> Result<Arc<Shared>> {
        crate::data::private_folder(&config.data)
            .map_err(|e| Error::internal_msg(format!("create {}: {e}", config.data.display())))?;
        let geo = Arc::new(Geo::open(config.geoip.as_deref())?);
        let safety = Arc::new(Blocklists::new(Sources {
            file: config.blocklist.clone(),
            feeds: config.blocklist_urls.clone(),
            folder: config.lists(),
            google: config.safe_browsing.clone(),
        })?);
        // TalusDB refuses a folder in use, so a second server stops here,
        // before it touches the database.
        let clicks = Arc::new(Clicks::open(&config.clicks())?);
        let db = Arc::new(Db::open(&config.database(), &config.site.host)?);
        let store: Arc<dyn Store> = db.clone();
        let routes = Arc::new(Routes::new(store.clone())?);
        let webhooks = Webhooks::default();
        let waker = webhooks.waker();
        let queue = ClickQueue::start(clicks.clone(), db.clone(), move || waker.wake())
            .map_err(Error::internal)?;
        let queue = Arc::new(queue);
        telemetry::watch_queue(&queue);
        let sampler = Sampler::start().map_err(Error::internal)?;
        let disk = Arc::new(DataFolder(config.data.clone()));
        let core = Arc::new(Core {
            site: config.site.clone(),
            access: Access::open(&*db, config.fixed)?,
            meter: Arc::new(Gauges {
                sampler: sampler.clone(),
                db: db.clone(),
                clicks: clicks.clone(),
                queue: queue.clone(),
                disk: disk.clone(),
                started_at: now(),
            }),
            disk,
            store,
            clicks,
            safety: safety.clone(),
            releases: Arc::new(GitHub::new(
                crate::VERSION,
                config.releases.clone(),
                config.update_request.clone(),
                config.update_problem.clone(),
            )),
            scanning: Mutex::default(),
            dns: Arc::new(TxtClient::new(config.dns)),
            routes: routes.clone(),
            secret: db.secret()?,
            private_webhooks: config.private_webhooks,
        });
        load_sites(&core)?;
        webhooks.start(core.clone()).map_err(Error::internal)?;
        Ok(Arc::new(Shared {
            config,
            core,
            db,
            routes,
            safety,
            geo,
            limits: Arc::default(),
            queue,
            webhooks,
            sampler,
        }))
    }

    /// The code that sets this server up, while it is new.
    #[must_use]
    pub fn setup_code(&self) -> Option<String> {
        self.core.access.setup_code()
    }

    /// Where clicks go.
    #[must_use]
    pub fn queue(&self) -> &ClickQueue {
        &self.queue
    }

    /// The database.
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Store what is queued and stop the workers. This blocks.
    pub fn close(&self) {
        self.queue.stop();
        self.webhooks.stop();
        self.sampler.stop();
    }
}

/// Work that runs on one core only, on a schedule.
fn jobs(app: App, shared: &Arc<Shared>, logger: &Logger) -> App {
    // A job first runs after its period, which a server that restarts
    // often would never reach. The blocklist may also have changed while
    // the server was stopped.
    let (first, log) = (shared.clone(), logger.clone());
    kinetio::spawn(async move {
        let done = kinetio::spawn_blocking(move || {
            first.db.clean(now())?;
            // What is known already, before the web is asked for more.
            scan(&first.core, Ask::Lists)?;
            first.safety.refresh();
            scan(&first.core, Ask::Patient)
        });
        if let Err(e) = done.await {
            log.error("first scan failed", &[("err", &e)]);
        }
    });
    // Not at once: a server that fails and starts again every few seconds
    // must not ask GitHub each time.
    let (first, log) = (shared.clone(), logger.clone());
    kinetio::spawn(async move {
        kinetio::time::sleep(Duration::from_secs(60)).await;
        let done = kinetio::spawn_blocking(move || follow_releases(&first.core));
        if let Err(e) = done.await {
            log.error("first look for a new release failed", &[("err", &e)]);
        }
    });
    let job = |name: &str, every: Duration, work: fn(&Shared) -> Result<()>| {
        let shared = shared.clone();
        Job::new(name, every, async move |_: Ctx| {
            let shared = shared.clone();
            kinetio::spawn_blocking(move || work(&shared)).await
        })
        .logger(logger.clone())
    };
    app.server(job("clean", Duration::from_secs(60 * 60), |s| {
        s.limits.clean();
        s.db.clean(now())
    }))
    .server(job("blocklist", Duration::from_secs(5 * 60), |s| {
        if s.safety.reload()? {
            scan(&s.core, Ask::Lists)
        } else {
            Ok(())
        }
    }))
    .server(job("lists", Duration::from_secs(60 * 60), |s| {
        if s.safety.refresh() {
            scan(&s.core, Ask::Lists)
        } else {
            Ok(())
        }
    }))
    // Links made while Safe Browsing was away.
    .server(job("owing", Duration::from_secs(10 * 60), |s| {
        if s.safety.take_owing() {
            scan(&s.core, Ask::Patient)
        } else {
            Ok(())
        }
    }))
    .server(job("scan", Duration::from_secs(24 * 60 * 60), |s| {
        scan(&s.core, Ask::Patient)
    }))
    .server(job("releases", Duration::from_secs(24 * 60 * 60), |s| {
        follow_releases(&s.core)
    }))
}

/// The middleware of every API call.
fn api(logger: &Logger, https: bool) -> Vec<Middleware> {
    vec![
        load_shed(256),
        kakarot_otel::middleware(),
        middleware::default(logger.clone(), TIMEOUT),
        cookies(https),
    ]
}

/// What to say to someone who opened a new server at another address than
/// `BASE_URL`, where the app would not work after the setup.
fn new_server(routes: &Routes, core: &Core, req: &Request<'_>) -> Option<Response> {
    let host = req.header("host").unwrap_or_default();
    (routes.domain(host) != Some(1)).then(|| {
        let url = core.site.short_url(&core.site.host, "setup");
        Response::text(format!(
            "This server is new. Set it up at {url}\n\n\
             If people reach it at another address, set BASE_URL to that and start it again.\n"
        ))
        .header("cache-control", "no-store")
    })
}

/// The link that `/{code}+` shows instead of opening.
fn preview_of(code: &str) -> Option<&str> {
    code.strip_suffix('+')
        .or_else(|| code.strip_suffix("%2B"))
        .or_else(|| code.strip_suffix("%2b"))
}

fn router(
    shared: &Arc<Shared>,
    eps: &ShortEndpoints,
    mws: &[Middleware],
    hashing: &Rc<Semaphore>,
) -> Router {
    let r = Router::new();
    let https = shared.config.site.https;
    r.layer(Layer::new(
        async move |ctx: Ctx, _req: &Request<'_>, inner: httpx::Inner<'_>| {
            let r = inner
                .run(ctx)
                .await
                .header("x-content-type-options", "nosniff");
            if https {
                r.header("strict-transport-security", "max-age=31536000")
            } else {
                r
            }
        },
    ));
    r.layer(kakarot_otel::http());
    let callers = Callers {
        core: shared.core.clone(),
        trust_proxy: shared.config.trust_proxy.clone(),
    };
    r.layer(callers.rest());

    eps.register_http(&r, mws);
    r.serve_openapi(
        "GET /api/openapi.json",
        httpx::Info::new("short", crate::VERSION),
    );
    r.handle_fn("GET /healthz", async |_: Ctx, _: &Request<'_>| {
        Response::text("ok\n")
    });

    // Caddy asks this before it gets a certificate for a domain.
    let routes = shared.routes.clone();
    let main = shared.config.site.host.clone();
    r.handle_fn(
        "GET /api/tls-allowed",
        async move |_: Ctx, req: &Request<'_>| {
            let domain = req.query_param("domain").unwrap_or_default();
            let ours = domain == main.as_str() || routes.is_custom(&domain);
            Response::new(if ours {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            })
        },
    );

    let redirects = Rc::new(Redirects {
        core: shared.core.clone(),
        routes: shared.routes.clone(),
        queue: shared.queue.clone(),
        geo: shared.geo.clone(),
        limits: shared.limits.clone(),
        hashing: hashing.clone(),
        trust_proxy: shared.config.trust_proxy.clone(),
        visits: shared.sampler.tally(),
        outcomes: redirect::outcomes(),
    });

    // The app is on the main domain only: a custom domain belongs to one
    // account, and has nothing but its links.
    for pattern in ["GET /{$}", "GET /app", "GET /app/{rest...}"] {
        let (routes, core) = (shared.routes.clone(), shared.core.clone());
        r.handle_fn(pattern, async move |_: Ctx, req: &Request<'_>| {
            let host = req.header("host").unwrap_or_default();
            if core.access.needs_setup() {
                new_server(&routes, &core, req).unwrap_or_else(|| {
                    Response::new(StatusCode::FOUND)
                        .header("location", "/setup")
                        .header("cache-control", "no-store")
                })
            } else if routes.domain(host) != Some(1) {
                pages::missing(&format!("{host}{}", req.path()))
            } else {
                ui::app(req)
            }
        });
    }
    let setup = redirects.clone();
    let (routes, core) = (shared.routes.clone(), shared.core.clone());
    r.handle_fn("GET /setup", async move |_: Ctx, req: &Request<'_>| {
        if core.access.needs_setup() {
            new_server(&routes, &core, req).unwrap_or_else(|| ui::app(req))
        } else {
            // A link from before this page may have the name.
            setup.visit(req, "setup").await
        }
    });
    r.handle_fn("GET /assets/{name}", async |_: Ctx, req: &Request<'_>| {
        let name = format!("assets/{}", req.param("name").unwrap_or_default());
        ui::file(req, &name).unwrap_or_else(|| Response::new(StatusCode::NOT_FOUND))
    });

    let get = redirects.clone();
    r.handle_fn("GET /{code}", async move |_: Ctx, req: &Request<'_>| {
        let code = req.param("code").unwrap_or_default();
        // No code has a dot; the app's icons and service worker do.
        let file = if code.contains('.') {
            ui::file(req, code)
        } else {
            None
        };
        match file {
            Some(f) => f,
            None => match preview_of(code) {
                Some(code) => get.preview(req, code).await,
                None => get.visit(req, code).await,
            },
        }
    });
    r.handle_fn("POST /{code}", async move |_: Ctx, req: &Request<'_>| {
        let code = req.param("code").unwrap_or_default();
        match preview_of(code) {
            Some(code) => redirects.report(req, code).await,
            None => redirects.unlock(req, code).await,
        }
    });
    r
}

/// The server for one core, on `listener` or the configured address.
///
/// # Errors
/// When the address cannot be used.
pub fn server(
    shared: &Arc<Shared>,
    listener: Option<kinetio::net::TcpListener>,
    logger: &Logger,
) -> Result<impl kakarot::Server + use<>> {
    let hashing = Rc::new(Semaphore::new(HASHES));
    let eps = ShortEndpoints::new(Rc::new(Short {
        core: shared.core.clone(),
        limits: shared.limits.clone(),
        knows_countries: shared.geo.is_known(),
        hashing: hashing.clone(),
        webhooks: shared.webhooks.waker(),
    }));
    let mws = api(logger, shared.config.site.https);
    let rpc = eps.grpc(&mws);
    rpc.intercept(
        Callers {
            core: shared.core.clone(),
            trust_proxy: shared.config.trust_proxy.clone(),
        }
        .rpc(),
    );
    let service = RpcRoutes::new()
        .add_service(rpc)
        .fallback(router(shared, &eps, &mws, &hashing).build());
    let listener = match listener {
        Some(l) => l,
        None => kinetio::net::TcpListener::bind_reuseport(shared.config.listen)
            .map_err(|e| Error::internal_msg(format!("listen on {}: {e}", shared.config.listen)))?,
    };
    let mut config = kinetio_http::Config::default();
    config.max_body_size = MAX_BODY;
    config.keep_alive_timeout = KEEP_ALIVE;
    Ok(grpcx::Server::on(listener, service).config(config))
}

/// The app for one core. Core 0 also runs the scheduled work.
///
/// # Errors
/// When the address cannot be used.
pub fn build(core: usize, shared: &Arc<Shared>) -> Result<App> {
    let logger = Logger::default();
    let app = App::new("short")
        .logger(logger.clone())
        .server(server(shared, None, &logger)?);
    Ok(if core == 0 {
        jobs(app, shared, &logger)
    } else {
        app
    })
}
