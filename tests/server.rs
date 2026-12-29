//! Every feature, against the real server.

mod support;

use std::collections::HashSet;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use support::*;

const DAY: i64 = 86_400;

#[test]
fn accounts() {
    let s = Server::start(&[]);
    let made = s.rpc(
        "",
        "SignUp",
        json!({"email": "ann@example.com", "password": "correct horse"}),
    );
    let set = &made.headers["set-cookie"];
    assert!(
        set.contains("HttpOnly") && set.contains("SameSite=Lax") && !set.contains("Secure"),
        "{set}"
    );
    let ann = cookie(&made);
    assert_eq!(
        made.json(),
        json!({"email": "ann@example.com", "retentionDays": 365, "role": "member"})
    );

    let twice = s.rpc(
        "",
        "SignUp",
        json!({"email": "Ann@Example.com", "password": "correct horse"}),
    );
    assert_eq!(twice.status, 409, "{twice:?}");
    assert_eq!(
        s.rpc("", "SignUp", json!({"email": "x", "password": "y"}))
            .status,
        400
    );

    let wrong = s.rpc(
        "",
        "SignIn",
        json!({"email": "ann@example.com", "password": "wrong"}),
    );
    let nobody = s.rpc(
        "",
        "SignIn",
        json!({"email": "bob@example.com", "password": "wrong"}),
    );
    assert_eq!(
        (wrong.status, &wrong.json()["message"]),
        (401, &nobody.json()["message"])
    );
    let again = s.rpc(
        "",
        "SignIn",
        json!({"email": "ANN@example.com", "password": "correct horse"}),
    );
    assert_eq!(again.status, 200);

    assert_eq!(s.rpc("", "GetAccount", json!({})).status, 401);
    assert_eq!(
        s.rpc("short_session=forged", "GetAccount", json!({}))
            .status,
        401
    );
    let changed = s.ok(&ann, "UpdateSettings", json!({"retentionDays": 90}));
    assert_eq!(changed["retentionDays"], 90);
    assert_eq!(
        s.rpc(&ann, "UpdateSettings", json!({"retentionDays": 1}))
            .status,
        400
    );

    // Another site may not use the visitor's session, by POST or GET.
    let url = s.url("/short.ShortService/GetAccount");
    let post = s
        .agent
        .post(&url)
        .header("cookie", &ann)
        .header("content-type", "application/json");
    assert_eq!(
        read(post.header("sec-fetch-site", "cross-site").send("{}")).status,
        401
    );
    let get = s
        .agent
        .get(format!("{url}?connect=v1&encoding=json&message=%7B%7D"));
    assert_ne!(read(get.header("cookie", &ann).call()).status, 200);
    // Nor does the REST API take it.
    assert_eq!(
        read(
            s.agent
                .get(s.url("/api/v1/links"))
                .header("cookie", &ann)
                .call()
        )
        .status,
        401
    );

    let out = s.rpc(&ann, "SignOut", json!({}));
    assert!(out.headers["set-cookie"].contains("Max-Age=0"));
    assert_eq!(s.rpc(&ann, "GetAccount", json!({})).status, 401);
    assert_eq!(
        s.ok(&cookie(&again), "GetAccount", json!({}))["email"],
        "ann@example.com"
    );
}

#[test]
fn links() {
    let s = Server::start(&[]);
    let (ann, bob) = (s.sign_up("ann@example.com"), s.sign_up("bob@example.com"));

    let random = s.shorten(&ann, "example.com/a?b=c", "");
    let code = random["code"].as_str().unwrap();
    assert_eq!(code.len(), 7);
    assert_eq!(random["shortUrl"], s.url(&format!("/{code}")));
    let go = s.visit(&format!("/{code}"), &[]);
    assert_eq!(
        (go.status, go.location()),
        (302, "https://example.com/a?b=c")
    );
    assert_eq!(go.headers["cache-control"], "no-store");

    // A code remembered as missing works as soon as it is made.
    assert_eq!(s.visit("/launch", &[]).status, 404);
    let launch = s.shorten(&ann, "https://example.com/one", "launch");
    assert_eq!(
        s.visit("/launch", &[]).location(),
        "https://example.com/one"
    );
    assert_eq!(
        s.visit("/Launch", &[]).status,
        404,
        "codes are case-sensitive"
    );

    let refused = |body: Value| {
        let a = s.rpc(&ann, "ShortenLink", body);
        assert!(matches!(a.status, 400 | 409), "{a:?}");
        a.json()["message"].as_str().unwrap().to_owned()
    };
    let host = s.host();
    assert_eq!(
        refused(json!({"url": "https://example.com", "alias": "launch"})),
        format!("{host}/launch is taken. Try another name.")
    );
    assert!(
        refused(json!({"url": "https://example.com", "alias": "app"})).contains("used by the app")
    );
    assert!(refused(json!({"url": "http://192.168.1.1/"})).contains("private network"));
    assert!(refused(json!({"url": "https://example.com", "expiresAt": "1000"})).contains("future"));
    assert!(
        refused(json!({"url": "https://example.com", "host": "go.example.com"}))
            .contains("one of your domains")
    );

    // An edit is seen at once, and only its owner can make it.
    let id = &launch["id"];
    for (method, body) in [
        (
            "UpdateLink",
            json!({"id": id, "url": "https://evil.example"}),
        ),
        ("DeleteLink", json!({"id": id})),
        ("GetLink", json!({"id": id})),
        ("GetStats", json!({"id": id})),
        ("RestoreLink", json!({"id": id})),
    ] {
        assert_eq!(s.rpc(&bob, method, body.clone()).status, 404, "{method}");
        assert_eq!(s.rpc("", method, body).status, 401, "{method}");
    }
    let edited = s.ok(
        &ann,
        "UpdateLink",
        json!({"id": id, "url": "https://example.com/two"}),
    );
    assert_eq!(edited["url"], "https://example.com/two");
    assert_eq!(
        s.visit("/launch", &[]).location(),
        "https://example.com/two"
    );

    // Delete, undo, delete, and use the name again.
    s.ok(&ann, "DeleteLink", json!({"id": id}));
    assert_eq!(s.visit("/launch", &[]).status, 404);
    assert_eq!(
        s.rpc(
            &bob,
            "ShortenLink",
            json!({"url": "https://b.example", "alias": "launch"})
        )
        .status,
        409
    );
    s.ok(&ann, "RestoreLink", json!({"id": id}));
    assert_eq!(s.visit("/launch", &[]).status, 302);
    s.ok(&ann, "DeleteLink", json!({"id": id}));
    s.shorten(&ann, "https://example.com/three", "launch");
    assert_eq!(
        s.visit("/launch", &[]).location(),
        "https://example.com/three"
    );

    // Expiry.
    let soon = now() + 2;
    let l = s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://example.com", "alias": "sale", "expiresAt": soon.to_string()}),
    );
    assert_eq!(
        (s.visit("/sale", &[]).status, l["status"].as_str()),
        (302, Some("active"))
    );
    eventually("the link ends", || s.visit("/sale", &[]).status == 410);
    assert!(
        s.visit("/sale", &[])
            .text
            .contains("This link stopped working on")
    );
    let l = s.ok(&ann, "UpdateLink", json!({"id": l["id"], "expiresAt": "0"}));
    assert_eq!(
        (s.visit("/sale", &[]).status, l["status"].as_str()),
        (302, Some("active"))
    );
}

fn now() -> i64 {
    short::domain::now()
}

#[test]
fn listing() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let rows: Vec<Value> = (0..7)
        .map(|i| json!({"url": format!("https://example.com/{i}"), "alias": format!("link-{i}")}))
        .collect();
    s.ok(&ann, "ImportLinks", json!({"links": rows}));
    s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://other.example/100%_off", "expiresAt": (now() + 1).to_string()}),
    );
    for _ in 0..3 {
        s.visit("/link-3", &[]);
    }
    s.visit("/link-5", &[]);
    let list = |body: Value| s.ok(&ann, "ListLinks", body);
    let codes = |page: &Value| -> Vec<String> {
        page["links"].as_array().map_or(vec![], |l| {
            l.iter()
                .map(|l| l["code"].as_str().unwrap().to_owned())
                .collect()
        })
    };
    eventually("the clicks are counted", || {
        codes(&list(json!({"sort": "clicks", "limit": 2}))) == ["link-3", "link-5"]
    });
    let top = list(json!({"sort": "clicks", "limit": 2}));
    let recent: Vec<i64> = top["links"][0]["recent"]
        .as_array()
        .unwrap()
        .iter()
        .map(int)
        .collect();
    assert_eq!((recent.len(), recent.iter().sum::<i64>()), (14, 3));

    // Pages do not repeat or skip, in either order.
    for sort in ["newest", "clicks"] {
        let (mut seen, mut cursor) = (Vec::new(), String::new());
        loop {
            let page = list(json!({"sort": sort, "limit": 3, "cursor": cursor}));
            seen.extend(codes(&page));
            cursor = page["next"].as_str().unwrap_or_default().to_owned();
            if cursor.is_empty() {
                break;
            }
        }
        assert_eq!(
            (seen.len(), seen.iter().collect::<HashSet<_>>().len()),
            (8, 8),
            "{sort}"
        );
    }
    assert_eq!(codes(&list(json!({"query": "LINK-4"}))), ["link-4"]);
    assert_eq!(
        codes(&list(json!({"query": "%_"}))).len(),
        1,
        "no wildcards"
    );
    eventually("the link ends", || {
        codes(&list(json!({"status": "expired"}))).len() == 1
    });
    assert_eq!(codes(&list(json!({"status": "active"}))).len(), 7);
    assert_eq!(s.rpc(&ann, "ListLinks", json!({"cursor": "x"})).status, 400);

    let o = s.ok(&ann, "GetOverview", json!({}));
    assert_eq!((int(&o["links"]), int(&o["clicks30d"])), (8, 4));
    assert_eq!(o["topLink"], format!("{}/link-3", s.host()));
}

#[test]
fn a_new_server_waits_for_its_owner() {
    let mut s = Server::fresh(&[]);
    assert_eq!(s.ok("", "GetSite", json!({}))["needsSetup"], true);
    for path in ["/", "/app", "/app/sign-in"] {
        assert_eq!(s.visit(path, &[]).location(), "/setup", "{path}");
    }
    // The app, or what stands in for it in a build without one.
    let app = s.visit("/setup", &[]).text;
    let is_app = app.contains("id=\"root\"") || app.contains("The web app is not in this build");
    assert!(is_app, "{app}");
    // At another address, it says which one is right.
    let lost = s.visit("/setup", &[("host", "other.example.com")]);
    assert!(lost.text.contains(&s.url("/setup")), "{lost:?}");

    // Nobody gets in before the owner.
    let bob = json!({"email": "bob@example.com", "password": "correct horse"});
    assert_eq!(s.rpc("", "SignUp", bob.clone()).status, 403);
    let link = json!({"url": "https://example.com"});
    assert_eq!(s.rpc("", "ShortenLink", link.clone()).status, 401);
    let mut admin = s.setup();
    admin["code"] = json!("0000-0000-0000");
    for (method, body) in [
        ("CheckSetup", json!({"code": "0000-0000-0000"})),
        ("CheckSetup", json!({})),
        ("FinishSetup", admin),
    ] {
        let a = s.rpc("", method, body);
        assert_eq!(a.status, 400, "{a:?}");
    }

    // Each start has a new code.
    let old = s.setup_code();
    s.down();
    s.up();
    eventually("there is a new code", || s.setup_code() != old);
    assert_eq!(s.rpc("", "CheckSetup", json!({"code": old})).status, 400);
    let typed = s.setup_code().to_lowercase().replace('-', " ");
    let found = s.ok("", "CheckSetup", json!({"code": typed}));
    let folder = s.dir.path().join("data");
    assert_eq!(found["folder"], folder.to_str().unwrap());
    assert!(int(&found["freeBytes"]) > 0);
    assert!(found.get("allowSignUp").is_none());

    let mut admin = s.setup();
    admin["retentionDays"] = json!(7);
    assert_eq!(s.rpc("", "FinishSetup", admin).status, 400);
    let mut admin = s.setup();
    admin["retentionDays"] = json!(90);
    let made = s.rpc("", "FinishSetup", admin.clone());
    let ann = cookie(&made);
    assert_eq!(
        made.json(),
        json!({
            "email": "admin@example.com",
            "retentionDays": 90,
            "isAdmin": true,
            "role": "administrator",
        })
    );

    // It can be done once, and the choices hold after a restart.
    for _ in 0..2 {
        assert_eq!(s.rpc("", "FinishSetup", admin.clone()).status, 409);
        assert_eq!(s.rpc("", "CheckSetup", json!({"code": ""})).status, 409);
        assert_eq!(s.visit("/setup", &[]).status, 404);
        let site = s.ok("", "GetSite", json!({}));
        for name in ["needsSetup", "allowSignUp"] {
            assert!(site.get(name).is_none(), "{name}: {site}");
        }
        assert_eq!(s.rpc("", "SignUp", bob.clone()).status, 403);
        assert_eq!(s.rpc("", "ShortenLink", link.clone()).status, 401);
        assert_eq!(s.rpc(&ann, "GetServer", json!({})).status, 200);
        s.down();
        s.up();
    }
}

#[test]
fn two_owners_at_once() {
    let s = Server::fresh(&[]);
    let done: Vec<u16> = std::thread::scope(|t| {
        let tries: Vec<_> = (0..4)
            .map(|i| {
                let (s, mut admin) = (&s, s.setup());
                admin["email"] = json!(format!("admin{i}@example.com"));
                t.spawn(move || s.rpc("", "FinishSetup", admin).status)
            })
            .collect();
        tries.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let count = |status| done.iter().filter(|s| **s == status).count();
    assert_eq!((count(200), count(409)), (1, 3), "{done:?}");
}

#[test]
fn only_admins_change_the_server() {
    let mut s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let closed = json!({"allowSignUp": false});
    for (method, body) in [("GetServer", json!({})), ("UpdateServer", closed.clone())] {
        assert_eq!(s.rpc("", method, body.clone()).status, 401);
        assert_eq!(s.rpc(&ann, method, body).status, 403);
    }

    // Whoever runs the server can name an admin, while it runs.
    let name = |s: &Server, email: &str| s.command().args(["admin", email]).status().unwrap();
    assert!(!name(&s, "nobody@example.com").success());
    assert!(name(&s, "Ann@example.com").success());
    s.ok(&ann, "UpdateServer", closed);
    assert!(s.ok("", "GetSite", json!({})).get("allowSignUp").is_none());

    // The environment wins, and leaves the setting beneath as it was.
    s.down();
    s.set("ALLOW_SIGN_UP", "1");
    s.up();
    let now = s.ok(&ann, "UpdateServer", json!({"allowSignUp": true}));
    assert_eq!(
        (&now["allowSignUp"], &now["signUpIsFixed"]),
        (&json!(true), &json!(true))
    );
    s.down();
    s.set("ALLOW_SIGN_UP", "");
    s.up();
    let now = s.ok(&ann, "GetServer", json!({}));
    assert!(now.get("allowSignUp").is_none());
}

#[test]
fn metrics() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    assert_eq!(s.rpc("", "GetMetrics", json!({})).status, 401);
    assert_eq!(s.rpc(&ann, "GetMetrics", json!({})).status, 403);
    let made = s.ok(&ann, "CreateApiKey", json!({"name": "CI"}));
    let key = made["secret"].as_str().unwrap();
    for (key, status) in [("", 401), (key, 403)] {
        let a = s.rest(key, "GET", "/api/v1/metrics?after=1", None);
        assert_eq!(a.status, status, "{a:?}");
    }

    let admin = admin(&s);
    let read = |after: i64| s.ok(&admin, "GetMetrics", json!({"after": after}));
    let newest = |m: &Value| int(&m["samples"].as_array().unwrap().last().unwrap()["at"]);
    eventually("there is a sample", || read(0)["samples"].is_array());
    let first = read(0);
    let last = newest(&first);
    s.visit("/nothing-here", &[]);
    let mut later = Value::Null;
    eventually("the visit is counted", || {
        later = read(last);
        let samples = later["samples"].as_array();
        samples.is_some_and(|all| all.iter().any(|x| x["visits"].as_f64() > Some(0.0)))
    });
    // A key made for it reads the same, and no other does.
    let key = |permission: &str| {
        let body = json!({"name": "x", "permissions": [permission]});
        let made = s.ok(&admin, "CreateApiKey", body);
        let key = made["secret"].as_str().unwrap().to_owned();
        s.rest(&key, "GET", &format!("/api/v1/metrics?after={last}"), None)
    };
    assert_eq!(key("links").status, 403);
    let a = key("metrics");
    assert_eq!(a.status, 200, "{a:?}");
    assert_eq!(
        a.json()["samples"][0]["at"],
        json!(int(&later["samples"][0]["at"]))
    );

    let samples = later["samples"].as_array().unwrap();
    assert!(samples.iter().all(|x| int(&x["at"]) > last), "{later}");
    assert!(int(&later["databaseBytes"]) > 0 && int(&later["diskTotal"]) > int(&later["diskFree"]));
    let cores = std::thread::available_parallelism().unwrap().get();
    assert_eq!(int(&later["cores"]), i64::try_from(cores).unwrap());
    if cfg!(target_os = "linux") {
        let x = &samples[0];
        assert!(int(&x["memory"]) > 0 && int(&later["memoryTotal"]) > int(&x["machineMemory"]));
    }
}

#[test]
fn sign_ups_can_be_closed() {
    let mut s = Server::start(&[]);
    assert_eq!(s.ok("", "GetSite", json!({}))["allowSignUp"], true);
    let ann = s.sign_up("ann@example.com");
    s.down();
    s.set("ALLOW_SIGN_UP", "0");
    s.up();
    assert!(s.ok("", "GetSite", json!({})).get("allowSignUp").is_none());
    let new = json!({"email": "bob@example.com", "password": "correct horse"});
    let refused = s.rpc("", "SignUp", new.clone());
    assert_eq!(refused.status, 403, "{refused:?}");
    // Nor is one made by the refused call.
    assert_eq!(s.rpc("", "SignIn", new).status, 401);
    // Those who have an account go on.
    assert_eq!(s.rpc(&ann, "GetAccount", json!({})).status, 200);
    let again = json!({"email": "ann@example.com", "password": "correct horse"});
    assert_eq!(s.rpc("", "SignIn", again).status, 200);
}

#[test]
fn changing_a_password_signs_out_everywhere_else() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let sign_in = |password: &str| {
        s.rpc(
            "",
            "SignIn",
            json!({"email": "ann@example.com", "password": password}),
        )
    };
    let thief = cookie(&sign_in("correct horse"));
    let bob = s.sign_up("bob@example.com");
    let change = |who: &str, current: &str, password: &str| {
        s.rpc(
            who,
            "ChangePassword",
            json!({"current": current, "password": password}),
        )
    };
    let wrong = change(&thief, "a guess", "battery staple");
    assert_eq!(wrong.status, 400, "{wrong:?}");
    assert!(wrong.text.contains("your password now"), "{wrong:?}");
    assert_eq!(change(&ann, "correct horse", "short").status, 400);
    assert_eq!(change("", "correct horse", "battery staple").status, 401);
    let key = s.ok(&ann, "CreateApiKey", json!({"name": "x"}))["secret"].clone();
    let by_key = s
        .agent
        .post(s.url("/short.ShortService/ChangePassword"))
        .header("authorization", format!("Bearer {}", key.as_str().unwrap()))
        .header("content-type", "application/json")
        .send(json!({"current": "correct horse", "password": "battery staple"}).to_string());
    assert_eq!(read(by_key).status, 403);

    assert_eq!(change(&ann, "correct horse", "battery staple").status, 200);
    assert_eq!(s.rpc(&thief, "GetAccount", json!({})).status, 401);
    assert_eq!(s.rpc(&ann, "GetAccount", json!({})).status, 200);
    assert_eq!(s.rpc(&bob, "GetAccount", json!({})).status, 200);
    assert_eq!(sign_in("correct horse").status, 401);
    assert_eq!(sign_in("battery staple").status, 200);
}

/// Guesses from many addresses count together, and do not lock the owner
/// out where they usually sign in.
#[test]
fn guesses_from_many_addresses() {
    let s = Server::start(&[("TRUST_PROXY", "1")]);
    let sign_in = |ip: &str, password: &str| {
        let r = s
            .agent
            .post(s.url("/short.ShortService/SignIn"))
            .header("content-type", "application/json")
            .header("x-forwarded-for", ip);
        read(r.send(json!({"email": "ann@example.com", "password": password}).to_string())).status
    };
    s.sign_up("ann@example.com");
    assert_eq!(sign_in("192.0.2.1", "correct horse"), 200);
    for i in 0..50 {
        assert_eq!(sign_in(&format!("198.51.100.{i}"), "a guess"), 401);
    }
    assert_eq!(sign_in("198.51.100.200", "correct horse"), 429);
    assert_eq!(sign_in("192.0.2.1", "correct horse"), 200);
}

/// The data holds password hashes and signing keys.
#[cfg(unix)]
#[test]
fn other_users_cannot_read_the_data() {
    use std::os::unix::fs::PermissionsExt;
    let mut s = Server::start(&[]);
    let mode = |p: &str| {
        let m = std::fs::metadata(s.dir.path().join(p)).unwrap();
        m.permissions().mode() & 0o777
    };
    assert_eq!((mode("data"), mode("data/short.db")), (0o700, 0o600));
    assert_eq!(
        (mode("data/short.db-wal"), mode("data/clicks")),
        (0o600, 0o700)
    );
    let to = s.dir.path().join("copy");
    assert!(
        s.command()
            .arg("backup")
            .arg(&to)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(mode("copy"), 0o700);
    // One made by an older version is closed too.
    s.down();
    let db = s.dir.path().join("data/short.db");
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
    s.up();
    assert_eq!(
        std::fs::metadata(&db).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn passwords_are_hashed_only_so_often() {
    let s = Server::start(&[("TRUST_PROXY", "1")]);
    let ann = s.sign_up("ann@example.com");
    // Rows that are refused before their password is hashed count too, and
    // keep this test short.
    let bad = vec![json!({"url": "nope", "password": "x"}); 200];
    s.ok(&ann, "ImportLinks", json!({"links": bad}));
    assert_eq!(
        s.rpc(&ann, "ImportLinks", json!({"links": bad})).status,
        429
    );
    // Links without passwords are not held up.
    s.shorten(&ann, "https://example.com", "plain");

    let bob = s.sign_up("bob@example.com");
    let links: Vec<Value> = (0..40)
        .map(|i| json!({"url": "https://example.com", "alias": format!("pw-{i}"), "password": "x"}))
        .collect();
    s.ok(&bob, "ImportLinks", json!({"links": links}));
    // One this long is wrong without hashing it.
    let long = "x".repeat(300);
    let unlock = |i: usize| {
        let r = s.agent.post(s.url(&format!("/pw-{}", i / 4)));
        let r = r.header("x-forwarded-for", "192.0.2.7");
        read(r.send_form([("password", &long)]))
    };
    assert_eq!(unlock(0).status, 403);
    assert!(
        (1..160)
            .map(unlock)
            .any(|a| a.status == 429 && a.text.contains("Wait a minute")),
        "one visitor may not try every link at once"
    );
}

#[test]
fn passwords() {
    let s = Server::start(&[("TRUST_PROXY", "1")]);
    let ann = s.sign_up("ann@example.com");
    let l = s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://example.com/doc", "alias": "secret", "password": "open me"}),
    );
    assert_eq!(l["hasPassword"], true);
    let page = s.visit("/secret", &[]);
    assert_eq!(page.status, 200);
    assert!(
        page.text.contains("This link has a password") && !page.text.contains("example.com/doc")
    );
    assert_eq!(s.unlock("/secret", "").status, 422);
    let right = s.unlock("/secret", "open me");
    assert_eq!(
        (right.status, right.location()),
        (303, "https://example.com/doc")
    );
    for _ in 0..4 {
        assert_eq!(s.unlock("/secret", "nope").status, 403);
    }
    assert!(s.unlock("/secret", "nope").text.contains("15 minutes"));
    assert_eq!(
        s.unlock("/secret", "open me").status,
        429,
        "locked, even with the right one"
    );
    assert_eq!(s.visit("/secret", &[]).status, 429);
    // Another visitor is not locked out. The address before the last is
    // the visitor's own word.
    let other = s
        .agent
        .post(s.url("/secret"))
        .header("x-forwarded-for", "10.0.0.1, 203.0.113.9");
    assert_eq!(read(other.send_form([("password", "open me")])).status, 303);

    s.ok(&ann, "UpdateLink", json!({"id": l["id"], "password": ""}));
    assert_eq!(s.visit("/secret", &[]).status, 302);
}

#[test]
fn behind_cloudflare_and_other_proxies() {
    let geo = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(geo.path(), geoip()).unwrap();
    let geo = geo.path().to_str().unwrap();
    let (id, us) = ("36.0.0.1", "200.0.0.1");
    let edge = "172.70.1.2";
    // Where a visitor is sent tells which address counted.
    let went = |trust: &str, headers: &[(&str, &str)]| {
        let s = Server::start(&[("TRUST_PROXY", trust), ("GEOIP_DB", geo)]);
        let ann = s.sign_up("ann@example.com");
        s.ok(
            &ann,
            "ShortenLink",
            json!({"url": "https://main.example/", "alias": "where", "targets": {"items": [
                {"url": "https://id.example/", "country": "ID"},
                {"url": "https://us.example/", "country": "US"},
            ]}}),
        );
        s.visit("/where", headers).location().to_owned()
    };
    let (to_id, to_us) = ("https://id.example/", "https://us.example/");

    // cloudflared on this machine, for a visitor who sent a header too.
    let tunnel = [
        ("cf-connecting-ip", us),
        ("x-forwarded-for", &format!("{id}, {us}")),
    ];
    for trust in ["1", "127.0.0.1", "127.0.0.1,cloudflare"] {
        assert_eq!(went(trust, &tunnel), to_us, "{trust}");
    }
    // Cloudflare, then a proxy that says only who connected to it.
    let chain = [("cf-connecting-ip", us), ("x-forwarded-for", edge)];
    assert_eq!(went("127.0.0.1,cloudflare", &chain), to_us);
    // The same headers from someone who went around Cloudflare.
    let around = [("cf-connecting-ip", us), ("x-forwarded-for", id)];
    assert_eq!(went("127.0.0.1,cloudflare", &around), to_id);
    // Two headers are one list.
    let two = [("x-forwarded-for", id), ("x-forwarded-for", us)];
    assert_eq!(went("127.0.0.1", &two), to_us);
    // From an address that is not on the list, nothing is believed.
    assert_eq!(went("10.0.0.1,cloudflare", &tunnel), to_id);
}

#[test]
fn clicks_and_targets() {
    let dir = tempfile::tempdir().unwrap();
    let geo = dir.path().join("geo.mmdb");
    std::fs::write(&geo, geoip()).unwrap();
    let mut s = Server::start(&[("TRUST_PROXY", "1"), ("GEOIP_DB", geo.to_str().unwrap())]);
    assert_eq!(s.ok("", "GetSite", json!({}))["knowsCountries"], true);
    let ann = s.sign_up("ann@example.com");
    let l = s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://main.example/", "alias": "launch", "targets": {"items": [
            {"url": "https://id-phone.example/", "country": "ID", "device": "phone"},
            {"url": "https://id.example/", "country": "ID"},
            {"url": "https://b.example/"},
        ]}}),
    );
    let visit = |ip: &str, ua: &str| {
        let a = s.visit(
            "/launch",
            &[
                ("x-forwarded-for", ip),
                ("user-agent", ua),
                ("referer", "https://www.news.example/x"),
            ],
        );
        a.location().to_owned()
    };
    assert_eq!(visit("36.0.0.1", PHONE), "https://id-phone.example/");
    assert_eq!(visit("36.0.0.1", LAPTOP), "https://id.example/");
    let mut sides = HashSet::new();
    for i in 0..30 {
        let ip = format!("200.0.0.{i}");
        let first = visit(&ip, LAPTOP);
        assert_eq!(
            visit(&ip, LAPTOP),
            first,
            "the same visitor gets the same side"
        );
        sides.insert(first);
    }
    assert_eq!(
        sides,
        HashSet::from([
            "https://main.example/".to_owned(),
            "https://b.example/".to_owned()
        ])
    );

    // None of these is a person visiting.
    s.visit("/launch", &[("user-agent", "Googlebot/2.1")]);
    s.visit(
        "/launch",
        &[("user-agent", LAPTOP), ("sec-purpose", "prefetch")],
    );
    assert_eq!(read(s.agent.head(s.url("/launch")).call()).status, 302);

    let stats = |days: i32| s.ok(&ann, "GetStats", json!({"id": l["id"], "days": days}));
    eventually("62 clicks are stored", || int(&stats(30)["clicks"]) == 62);
    let st = stats(7);
    assert_eq!(
        (
            int(&st["clicks"]),
            int(&st["visitors"]),
            st["days"].as_array().unwrap().len()
        ),
        (62, 32, 7)
    );
    let share = |list: &str, name: &str| {
        let found = st[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["name"].as_str().unwrap_or("") == name);
        found.map_or(0, |x| int(&x["clicks"]))
    };
    assert_eq!(
        (share("countries", "US"), share("countries", "ID")),
        (60, 2)
    );
    assert_eq!(
        (share("devices", "computer"), share("devices", "phone")),
        (61, 1)
    );
    assert_eq!(
        (share("browsers", "Chrome"), share("browsers", "Safari")),
        (61, 1)
    );
    assert_eq!(share("referrers", "news.example"), 62);
    let targets = st["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 4);
    assert_eq!(targets.iter().map(|t| int(&t["clicks"])).sum::<i64>(), 62);
    assert_eq!(targets.iter().map(|t| int(&t["visitors"])).sum::<i64>(), 32);

    // An edit keeps the ids of the targets that stay.
    let kept = l["targets"][1].clone();
    let l2 = s.ok(
        &ann,
        "UpdateLink",
        json!({"id": l["id"], "targets": {"items": [kept]}}),
    );
    assert_eq!(l2["targets"][0]["id"], kept["id"]);
    assert_eq!(l2["targets"].as_array().unwrap().len(), 1);

    // Bad targets are refused like any address.
    for t in [
        json!({"url": "http://10.0.0.1/", "country": "ID"}),
        json!({"url": "https://x.example/", "country": "Indonesia"}),
        json!({"url": "https://x.example/", "weight": 0}),
    ] {
        let a = s.rpc(
            &ann,
            "UpdateLink",
            json!({"id": l["id"], "targets": {"items": [t]}}),
        );
        assert_eq!(a.status, 400, "{a:?}");
    }

    // Clicks still waiting when the server stops are not lost.
    s.visit("/launch", &[("user-agent", LAPTOP)]);
    s.down();
    s.up();
    let l = s.ok(&ann, "GetLink", json!({"id": l["id"]}));
    assert_eq!(int(&l["clicks"]), 63);
    assert_eq!(
        int(&s.ok(&ann, "GetStats", json!({"id": l["id"]}))["clicks"]),
        63
    );
}

#[test]
fn a_repeated_request_makes_one_link() {
    let s = Server::start(&[]);
    let (ann, bob) = (s.sign_up("ann@example.com"), s.sign_up("bob@example.com"));
    let ask = json!({"url": "https://example.com/1", "alias": "once", "requestId": "r-1"});
    let first = s.ok(&ann, "ShortenLink", ask.clone());
    assert_eq!(s.ok(&ann, "ShortenLink", ask)["id"], first["id"]);
    let random = json!({"url": "https://example.com/2", "requestId": "r-2"});
    let second = s.ok(&ann, "ShortenLink", random.clone());
    let again = s.ok(&ann, "ImportLinks", json!({"links": [random.clone()]}));
    assert_eq!(again["rows"][0]["shortUrl"], second["shortUrl"]);
    assert_ne!(s.ok(&bob, "ShortenLink", random)["id"], second["id"]);
    let all = s.ok(&ann, "ListLinks", json!({}));
    assert_eq!(all["links"].as_array().unwrap().len(), 2);
    let long = json!({"url": "https://example.com", "requestId": "x".repeat(65)});
    assert_eq!(s.rpc(&ann, "ShortenLink", long).status, 400);
}

#[test]
fn import_and_qr() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let rows = json!([
        {"url": "https://example.com/1", "alias": "one"},
        {"url": "http://192.168.1.20/menu"},
        {"url": "https://example.com/2", "alias": "one"},
        {"url": "https://example.com/3", "expiresAt": (now() + DAY).to_string()},
    ]);
    let done = s.ok(&ann, "ImportLinks", json!({"links": rows}));
    let errors: Vec<bool> = done["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["error"].is_string())
        .collect();
    assert_eq!(errors, [false, true, true, false]);
    assert_eq!(done["rows"][0]["shortUrl"], s.url("/one"));
    let many = vec![json!({"url": "https://example.com"}); 201];
    assert_eq!(
        s.rpc(&ann, "ImportLinks", json!({"links": many})).status,
        400
    );

    let qr = s.ok("", "GetQrCode", json!({"code": "one"}));
    assert!(qr["svg"].as_str().unwrap().contains("<svg"));
    assert_eq!(s.rpc("", "GetQrCode", json!({"code": "a/b"})).status, 400);
    assert_eq!(
        s.rpc(
            "",
            "GetQrCode",
            json!({"code": "one", "host": "evil.example"})
        )
        .status,
        400
    );
}

#[test]
fn rest_api() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let made = s.ok(&ann, "CreateApiKey", json!({"name": "CI"}));
    let key = made["secret"].as_str().unwrap();
    assert!(key.starts_with("sk_") && key.starts_with(made["key"]["prefix"].as_str().unwrap()));

    for bad in ["", "sk_wrong", "wrong"] {
        assert_eq!(
            s.rest(bad, "GET", "/api/v1/links", None).status,
            401,
            "{bad}"
        );
        let made = s.rest(
            bad,
            "POST",
            "/api/v1/links",
            Some(json!({"url": "https://example.com"})),
        );
        assert_eq!(made.status, 401, "{bad}");
    }
    let a = s.rest(
        key,
        "POST",
        "/api/v1/links",
        Some(json!({"url": "https://example.com", "alias": "api-link"})),
    );
    assert_eq!(a.status, 201, "{a:?}");
    let l = a.json();
    assert_eq!(l["short_url"], s.url("/api-link"));
    let path = format!("/api/v1/links/{}", l["id"]);
    let a = s.rest(key, "PATCH", &path, Some(json!({"url": "https://example.com/new", "targets": {"items": [{"url": "https://id.example", "country": "ID"}]}})));
    assert_eq!(
        (a.status, a.json()["url"].as_str()),
        (200, Some("https://example.com/new")),
        "{a:?}"
    );
    assert_eq!(
        s.rest(key, "GET", &path, None).json()["targets"][0]["country"],
        "ID"
    );
    let bad = s.rest(
        key,
        "POST",
        "/api/v1/links",
        Some(json!({"url": "ftp://example.com"})),
    );
    assert_eq!(
        (bad.status, bad.json()["error"]["fields"]["url"].is_string()),
        (400, true),
        "{bad:?}"
    );
    let list = s.rest(key, "GET", "/api/v1/links?limit=10&query=api", None);
    assert_eq!(list.json()["links"].as_array().unwrap().len(), 1);
    assert_eq!(
        s.rest(key, "GET", &format!("{path}/stats?days=7"), None)
            .json()["days"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    let a = s.rest(
        key,
        "POST",
        "/api/v1/links/import",
        Some(json!({"links": [{"url": "https://example.com/1"}]})),
    );
    assert_eq!(a.json()["rows"][0]["error"], "", "{a:?}");
    assert_eq!(s.rest(key, "DELETE", &path, None).status, 200);
    assert_eq!(s.rest(key, "GET", &path, None).status, 404);

    // A key is for links. It cannot make itself a successor, say.
    for (method, body) in [
        ("CreateApiKey", json!({"name": "more"})),
        ("ListApiKeys", json!({})),
        ("AddDomain", json!({"host": "go.example.com"})),
        ("CreateWebhook", json!({"url": "https://example.com"})),
        ("UpdateSettings", json!({"retentionDays": 90})),
    ] {
        let url = format!("/short.ShortService/{method}");
        assert_eq!(
            s.rest(key, "POST", &url, Some(body)).status,
            403,
            "{method}"
        );
    }
    let a = s.rest(
        key,
        "POST",
        "/short.ShortService/ListLinks",
        Some(json!({})),
    );
    assert_eq!(a.status, 200);

    let keys = s.ok(&ann, "ListApiKeys", json!({}));
    assert!(int(&keys["keys"][0]["lastUsedAt"]) > 0);
    assert!(!keys.to_string().contains(key));
    let id = &made["key"]["id"];
    s.ok(&ann, "RevokeApiKey", json!({"id": id}));
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 401);
    s.ok(&ann, "RestoreApiKey", json!({"id": id}));
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 200);

    let spec = s.visit("/api/openapi.json", &[]).json();
    let create = &spec["paths"]["/api/v1/links"]["post"];
    assert!(create.is_object(), "{spec}");
    assert!(!spec.to_string().contains("SignIn"));
}

#[test]
fn domains() {
    let records = Arc::new(Mutex::new(Vec::new()));
    let s = Server::start(&[("DNS_SERVER", &dns(&records).to_string())]);
    let (ann, bob) = (s.sign_up("ann@example.com"), s.sign_up("bob@example.com"));
    let d = s.ok(
        &ann,
        "AddDomain",
        json!({"host": "https://Go.Example.com/"}),
    );
    assert_eq!(
        (d["host"].as_str(), d["recordName"].as_str()),
        (Some("go.example.com"), Some("_short.go.example.com"))
    );
    for bad in ["localhost", "a b.com", "1.2.3.4", "go.example.com"] {
        assert_eq!(
            s.rpc(&ann, "AddDomain", json!({"host": bad})).status,
            400,
            "{bad}"
        );
    }
    let check = |who: &str, d: &Value| s.ok(who, "CheckDomain", json!({"id": d["id"]}));
    assert_eq!(check(&ann, &d)["problem"], "The TXT record is missing.");
    records
        .lock()
        .unwrap()
        .push("short-verify=wrong".to_owned());
    assert_eq!(
        check(&ann, &d)["problem"],
        "The TXT record has another value."
    );
    assert_eq!(
        s.visit("/api/tls-allowed?domain=go.example.com", &[])
            .status,
        404
    );
    let on_domain =
        json!({"url": "https://example.com/theirs", "alias": "launch", "host": "go.example.com"});
    assert_eq!(
        s.rpc(&ann, "ShortenLink", on_domain.clone()).status,
        400,
        "not verified yet"
    );

    records
        .lock()
        .unwrap()
        .push(d["recordValue"].as_str().unwrap().to_owned());
    // Someone else's claim does not verify with this record.
    let b = s.ok(&bob, "AddDomain", json!({"host": "go.example.com"}));
    assert_ne!(b["recordValue"], d["recordValue"]);
    assert_eq!(
        check(&bob, &b)["problem"],
        "The TXT record has another value."
    );
    assert_eq!(check(&ann, &d)["verified"], true);
    assert_eq!(
        s.visit("/api/tls-allowed?domain=go.example.com", &[])
            .status,
        200
    );
    records
        .lock()
        .unwrap()
        .push(b["recordValue"].as_str().unwrap().to_owned());
    assert_eq!(
        check(&bob, &b)["problem"],
        "Another account already uses this domain."
    );
    let list = s.ok(&ann, "ListDomains", json!({}));
    assert_eq!(list["domains"][0]["verified"], true);

    // The same ending is a different link on each domain.
    s.shorten(&ann, "https://example.com/ours", "launch");
    let l = s.ok(&ann, "ShortenLink", on_domain.clone());
    assert_eq!(l["shortUrl"], "http://go.example.com/launch");
    assert_eq!(
        s.rpc(&bob, "ShortenLink", on_domain).status,
        400,
        "not bob's domain"
    );
    let at = |path: &str, host: &str| s.visit(path, &[("host", host)]);
    assert_eq!(
        at("/launch", "GO.example.com:443").location(),
        "https://example.com/theirs"
    );
    assert_eq!(
        at("/launch", &s.host()).location(),
        "https://example.com/ours"
    );
    // A name that is not a domain here has no links, whoever points it
    // here; one behind a proxy or an address is this server.
    for path in ["/launch", "/app", "/"] {
        assert_eq!(at(path, "unknown.example").status, 404, "{path}");
    }
    for host in ["short:8080", "10.0.0.7:8080", "[::1]:8080"] {
        let to = at("/launch", host);
        assert_eq!(to.location(), "https://example.com/ours", "{host}");
    }
    assert_eq!(at("/app", "go.example.com").status, 404);
    // A link may not lead to another short link.
    assert_eq!(
        s.rpc(
            &bob,
            "ShortenLink",
            json!({"url": "https://go.example.com/launch"})
        )
        .status,
        400
    );

    assert_eq!(
        s.rpc(&bob, "RemoveDomain", json!({"id": d["id"]})).status,
        404
    );
    let used = s.rpc(&ann, "RemoveDomain", json!({"id": d["id"]}));
    assert_eq!(
        (used.status, used.json()["message"].as_str()),
        (409, Some("1 link uses go.example.com. Delete it first."))
    );
    s.ok(&ann, "DeleteLink", json!({"id": l["id"]}));
    s.ok(&ann, "RemoveDomain", json!({"id": d["id"]}));
    assert_eq!(at("/launch", "go.example.com").status, 404);
    // Undo adds it again, with the record that is still in DNS.
    let d = s.ok(&ann, "AddDomain", json!({"host": "go.example.com"}));
    assert_eq!(check(&ann, &d)["verified"], true);
}

#[test]
fn a_domain_follows_its_dns_record() {
    let records = Arc::new(Mutex::new(Vec::new()));
    let s = Server::start(&[("DNS_SERVER", &dns(&records).to_string())]);
    let (ann, bob) = (s.sign_up("ann@example.com"), s.sign_up("bob@example.com"));
    let add = |who: &str| s.ok(who, "AddDomain", json!({"host": "go.example.com"}));
    let check = |who: &str, d: &Value| s.ok(who, "CheckDomain", json!({"id": d["id"]}));
    let (a, b) = (add(&ann), add(&bob));
    let value = |d: &Value| d["recordValue"].as_str().unwrap().to_owned();
    records.lock().unwrap().push(value(&a));
    assert_eq!(check(&ann, &a)["verified"], true);
    s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://example.com/old", "alias": "launch", "host": "go.example.com"}),
    );

    // The domain is sold: its new owner's record replaces the old one.
    *records.lock().unwrap() = vec![value(&b)];
    assert_eq!(check(&bob, &b)["verified"], true);
    let lost = &s.ok(&ann, "ListDomains", json!({}))["domains"][0];
    assert!(lost["verified"].is_null(), "{lost}");
    assert_eq!(lost["problem"], "Another account now has this domain.");
    let on = [("host", "go.example.com")];
    assert_eq!(s.visit("/launch", &on).status, 404, "not ann's any more");
    s.ok(
        &bob,
        "ShortenLink",
        json!({"url": "https://example.com/new", "alias": "launch", "host": "go.example.com"}),
    );
    assert_eq!(
        s.visit("/launch", &on).location(),
        "https://example.com/new"
    );
}

#[test]
fn webhooks() {
    let s = Server::start(&[("ALLOW_PRIVATE_WEBHOOKS", "1")]);
    let ann = s.sign_up("ann@example.com");
    let ((good, got), (bad, _fails)) = (receiver(204), receiver(503));
    let hook = s.ok(&ann, "CreateWebhook", json!({"url": good}));
    let secret = hook["secret"].as_str().unwrap();
    assert!(
        !s.ok(&ann, "ListWebhooks", json!({}))
            .to_string()
            .contains(secret)
    );
    let failing = s.ok(&ann, "CreateWebhook", json!({"url": bad}));
    assert_eq!(
        s.rpc(&ann, "CreateWebhook", json!({"url": good})).status,
        400,
        "already there"
    );

    // The hundredth click is a milestone; the others are not.
    let l = s.shorten(&ann, "https://example.com", "hot");
    for _ in 0..100 {
        s.visit("/hot", &[("user-agent", LAPTOP)]);
    }
    let (head, body) = got.recv_timeout(Duration::from_secs(10)).unwrap();
    let message: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        (message["event"].as_str(), message["clicks"].as_i64()),
        (Some("link.milestone"), Some(100))
    );
    assert_eq!(message["link"]["short_url"], l["shortUrl"]);
    let signature = head
        .lines()
        .find_map(|l| l.strip_prefix("x-short-signature: "))
        .unwrap();
    let at: i64 = signature.split(',').next().unwrap()[2..].parse().unwrap();
    assert_eq!(signature, short::usecase::sign(secret, at, &body));

    let sent = || {
        s.ok(&ann, "ListDeliveries", json!({}))["deliveries"]
            .as_array()
            .unwrap()
            .clone()
    };
    let statuses = || {
        let mut v: Vec<String> = sent()
            .iter()
            .map(|d| d["status"].as_str().unwrap().to_owned())
            .collect();
        v.sort();
        v
    };
    eventually("both were tried", || {
        sent().iter().all(|d| int(&d["attempts"]) == 1)
    });
    assert_eq!(statuses(), ["delivered", "waiting"]);
    let waiting = sent()
        .into_iter()
        .find(|d| d["status"] == "waiting")
        .unwrap();
    assert_eq!(
        (waiting["error"].as_str(), int(&waiting["nextAt"]) > now()),
        (Some("Error 503."), true)
    );
    let hooks = s.ok(&ann, "ListWebhooks", json!({}));
    assert_eq!(
        (
            hooks["webhooks"][0]["failing"].as_bool(),
            hooks["webhooks"][1]["failing"].as_bool()
        ),
        (Some(true), None)
    );

    // A test is tried once, and can be sent again by hand.
    s.ok(
        &ann,
        "TestWebhook",
        json!({"webhookId": failing["webhook"]["id"]}),
    );
    eventually("the test failed", || sent()[0]["status"] == "failed");
    s.ok(&ann, "RetryDelivery", json!({"id": sent()[0]["id"]}));
    assert_eq!(
        s.rpc(&ann, "RetryDelivery", json!({"id": waiting["id"]}))
            .status,
        404,
        "it is still being tried"
    );
    s.ok(
        &ann,
        "TestWebhook",
        json!({"webhookId": hook["webhook"]["id"]}),
    );
    let (_, body) = got.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["event"],
        "test"
    );

    let id = &hook["webhook"]["id"];
    s.ok(&ann, "DeleteWebhook", json!({"id": id}));
    assert_eq!(
        s.rpc(&ann, "TestWebhook", json!({"webhookId": id})).status,
        404
    );
    s.ok(&ann, "RestoreWebhook", json!({"id": id}));

    let bob = s.sign_up("bob@example.com");
    for method in ["TestWebhook", "DeleteWebhook", "RetryDelivery"] {
        let a = s.rpc(&bob, method, json!({"id": id, "webhookId": id}));
        assert!(matches!(a.status, 400 | 404), "{method}: {a:?}");
    }
}

#[test]
fn private_webhooks_are_refused() {
    let s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    let (url, got) = receiver(200);
    assert_eq!(
        s.rpc(&ann, "CreateWebhook", json!({"url": url})).status,
        400
    );
    // A public name that leads to a private address.
    let port = url.rsplit(':').next().unwrap();
    let sneaky = format!("http://localtest.me:{port}");
    let hook = s.ok(&ann, "CreateWebhook", json!({"url": sneaky}));
    s.ok(
        &ann,
        "TestWebhook",
        json!({"webhookId": hook["webhook"]["id"]}),
    );
    eventually("the test failed", || {
        s.ok(&ann, "ListDeliveries", json!({}))["deliveries"][0]["status"] == "failed"
    });
    assert!(got.try_recv().is_err());
}

#[test]
fn blocklist() {
    let dir = tempfile::tempdir().unwrap();
    let list = dir.path().join("bad.txt");
    std::fs::write(&list, "bad.example\n").unwrap();
    let mut s = Server::start(&[("BLOCKLIST_FILE", list.to_str().unwrap())]);
    let ann = s.sign_up("ann@example.com");
    let refused = s.rpc(
        &ann,
        "ShortenLink",
        json!({"url": "https://login.bad.example/"}),
    );
    assert!(
        refused.json()["message"]
            .as_str()
            .unwrap()
            .contains("reported"),
        "{refused:?}"
    );
    s.shorten(&ann, "https://worse.example/", "gift");
    assert_eq!(s.visit("/gift", &[]).status, 302);

    // The list grows: links made before are blocked too.
    s.down();
    std::fs::write(&list, "bad.example\nworse.example\n").unwrap();
    s.up();
    eventually("the link is blocked", || {
        s.visit("/gift", &[]).status == 403
    });
    let l = s.ok(&ann, "ListLinks", json!({"status": "blocked"}))["links"][0].clone();
    assert_eq!(l["code"], "gift");
    let l = s.ok(
        &ann,
        "UpdateLink",
        json!({"id": l["id"], "url": "https://fine.example/"}),
    );
    assert_eq!(l["status"], "active");
    assert_eq!(s.visit("/gift", &[]).location(), "https://fine.example/");

    // Deleting a link does not hide it from the scan.
    let l = s.shorten(&ann, "https://late.example/", "late");
    s.ok(&ann, "DeleteLink", json!({"id": l["id"]}));
    s.down();
    std::fs::write(&list, "late.example\n").unwrap();
    s.up();
    let blocked = || -> i64 {
        let db = rusqlite::Connection::open(s.dir.path().join("data/short.db")).unwrap();
        db.query_row(
            "SELECT is_blocked FROM links WHERE code = 'late'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    eventually("the deleted link is blocked", || blocked() == 1);
    s.ok(&ann, "RestoreLink", json!({"id": l["id"]}));
    assert_eq!(s.visit("/late", &[]).status, 403);
}

#[test]
fn new_releases() {
    // Any address of it answers with the release.
    let release = json!({
        "tag_name": "v9.9.9",
        "html_url": "https://github.com/gsoultan/short/releases/tag/v9.9.9",
        "assets": [],
    });
    let (url, _) = web_list(&Arc::new(Mutex::new(release.to_string())));
    let dir = tempfile::tempdir().unwrap();
    let request = dir.path().join("update");
    let s = Server::start(&[
        ("UPDATE_URL", &url),
        ("UPDATE_REQUEST", request.to_str().unwrap()),
    ]);
    let ann = s.sign_up("ann@example.com");
    let calls = [
        "GetVersion",
        "CheckVersion",
        "InstallVersion",
        "SetAutoUpdate",
    ];
    for method in calls {
        assert_eq!(s.rpc("", method, json!({})).status, 401, "{method}");
        assert_eq!(s.rpc(&ann, method, json!({})).status, 403, "{method}");
    }

    let root = admin(&s);
    let v = s.ok(&root, "GetVersion", json!({}));
    assert_eq!((&v["version"], v.get("newest")), (&json!("dev"), None));
    let v = s.ok(&root, "CheckVersion", json!({}));
    assert_eq!(
        (&v["newest"], &v["notesUrl"]),
        (&json!("9.9.9"), &release["html_url"])
    );
    assert!(int(&v["checkedAt"]) > 0 && v.get("checkFailed").is_none());

    // Built from source, it never asks for a package, and `short update`
    // installs none.
    let v = s.ok(&root, "SetAutoUpdate", json!({"on": true}));
    assert!(v["autoUpdate"] == true && v.get("canInstall").is_none());
    assert_eq!(s.rpc(&root, "InstallVersion", json!({})).status, 409);
    assert!(!request.exists());
    assert!(!s.command().arg("update").status().unwrap().success());
    let said = s.command().args(["update", "--check"]).output().unwrap();
    assert!(String::from_utf8_lossy(&said.stdout).contains("The newest release is 9.9.9."));
}

#[test]
fn lists_from_the_web() {
    let list = Arc::new(Mutex::new("bad.example\n".to_owned()));
    let (url, asked) = web_list(&list);
    let mut s = Server::start(&[("BLOCKLIST_URL", &url)]);
    let ann = s.sign_up("ann@example.com");
    let is_bad =
        |s: &Server, url: &str| s.rpc(&ann, "ShortenLink", json!({"url": url})).status == 400;
    eventually("the list is there", || {
        is_bad(&s, "https://login.bad.example/")
    });
    s.shorten(&ann, "https://worse.example/", "gift");

    // The list grows, and only what is new is downloaded.
    s.down();
    s.up();
    eventually("the list is checked", || {
        asked.lock().unwrap().contains(&304)
    });
    list.lock().unwrap().push_str("worse.example\n");
    s.down();
    s.up();
    eventually("the link is blocked", || {
        s.visit("/gift", &[]).status == 403
    });

    // Without the web, the copy is used.
    s.down();
    s.set("BLOCKLIST_URL", "http://127.0.0.1:1/list");
    s.up();
    assert!(!is_bad(&s, "https://bad.example/"), "another list");
    s.down();
    list.lock().unwrap().clear();
    s.set("BLOCKLIST_URL", &url);
    s.up();
    assert!(is_bad(&s, "https://bad.example/"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        is_bad(&s, "https://bad.example/"),
        "an empty list is no list"
    );
}

#[test]
fn links_that_hide_where_they_lead() {
    let s = Server::start(&[]);
    let (admin, ann) = (admin(&s), s.sign_up("ann@example.com"));
    let make = |url: &str| s.rpc(&ann, "ShortenLink", json!({"url": url}));
    let refused = make("https://bit.ly/3abc");
    assert!(
        refused.text.contains("Use the address it leads to"),
        "{refused:?}"
    );
    assert_eq!(make("https://maps.app.goo.gl/x").status, 200);
    s.ok(
        &admin,
        "SetSite",
        json!({"host": "evil.example", "rule": "block"}),
    );
    s.ok(
        &admin,
        "SetSite",
        json!({"host": "bit.ly", "rule": "allow"}),
    );
    assert_eq!(make("https://bit.ly/3abc").status, 200);
    let refused = make("https://search.example/url?q=https%3A%2F%2Fwww.evil.example%2F");
    assert!(refused.text.contains("reported as unsafe"), "{refused:?}");

    // Behind a rule for some visitors, too.
    let target = json!({"url": "https://evil.example/", "country": "ID"});
    let refused = s.rpc(
        &ann,
        "ShortenLink",
        json!({"url": "https://fine.example/", "targets": {"items": [target]}}),
    );
    assert!(refused.text.contains("reported as unsafe"), "{refused:?}");
}

/// The admin that [`Server::start`] made, signed in.
fn admin(s: &Server) -> String {
    let a = s.rpc(
        "",
        "SignIn",
        json!({"email": "admin@example.com", "password": "correct horse"}),
    );
    cookie(&a)
}

#[test]
fn previews_and_reports() {
    let s = Server::start(&[]);
    let (admin, ann) = (admin(&s), s.sign_up("ann@example.com"));
    s.shorten(&ann, "https://bank.example/?a=1&b=<i>", "bank");
    let page = s.visit("/bank+", &[]);
    assert_eq!(page.status, 200);
    assert!(
        page.text
            .contains("<li>https://bank.example/?a=1&amp;b=%3Ci%3E</li>"),
        "{page:?}"
    );
    assert_eq!(s.visit("/bank%2B", &[]).status, 200);
    assert_eq!(s.visit("/none+", &[]).status, 404);
    s.ok(
        &ann,
        "ShortenLink",
        json!({"url": "https://hidden.example/", "alias": "locked", "password": "x"}),
    );
    assert!(s.visit("/locked", &[]).text.contains("href=\"/locked+\""));
    let page = s.visit("/locked+", &[]).text;
    assert!(page.contains("asks for a password") && !page.contains("hidden.example"));

    let report = |site: &str| {
        read(
            s.agent
                .post(s.url("/bank+"))
                .header("sec-fetch-site", site)
                .send_empty(),
        )
        .status
    };
    let waiting = || int(&s.ok(&admin, "GetAccount", json!({}))["waitingReports"]);
    assert_eq!(report("cross-site"), 429);
    assert_eq!(waiting(), 0);
    assert_eq!((report("same-origin"), report("same-origin")), (200, 200));
    assert_eq!(waiting(), 1);
    assert_eq!(
        int(&s.ok(&ann, "GetAccount", json!({}))["waitingReports"]),
        0
    );
    let all = s.ok(&admin, "GetSafety", json!({}));
    let l = &all["links"][0];
    assert_eq!(
        (int(&l["reports"]), &l["owner"]),
        (1, &json!("ann@example.com"))
    );

    // Deleting it and making it again does not hide it.
    let id = &l["link"]["id"];
    s.ok(&ann, "DeleteLink", json!({"id": id}));
    let again = json!({"url": "https://bank.example/", "alias": "bank"});
    assert_eq!(s.rpc(&ann, "ShortenLink", again).status, 409);
    s.ok(&ann, "RestoreLink", json!({"id": id}));

    // It is fine after all.
    s.ok(&admin, "ReviewLink", json!({"id": id}));
    assert_eq!((waiting(), s.visit("/bank", &[]).status), (0, 302));
    assert!(
        (0..20).any(|_| report("none") == 429),
        "reports are limited"
    );
}

#[test]
fn the_admin_blocks_links_sites_and_accounts() {
    let mut s = Server::start(&[]);
    let (admin, ann) = (admin(&s), s.sign_up("ann@example.com"));
    let scam = s.shorten(&ann, "https://scam.example/", "scam");
    s.shorten(&ann, "https://pages.example/", "other");
    let id = &scam["id"];
    for (method, body) in [
        ("GetSafety", json!({})),
        ("FindLink", json!({"shortUrl": "scam"})),
        ("ReviewLink", json!({"id": id, "block": true})),
        ("SuspendAccount", json!({"userId": "1", "suspend": true})),
        ("SetSite", json!({"host": "a.example", "rule": "block"})),
    ] {
        assert_eq!(s.rpc("", method, body.clone()).status, 401, "{method}");
        assert_eq!(s.rpc(&ann, method, body).status, 403, "{method}");
    }

    // A link: its owner cannot free it.
    assert_eq!(s.visit("/scam", &[]).status, 302);
    let found = s.ok(&admin, "FindLink", json!({"shortUrl": s.url("/scam+")}));
    assert_eq!(&found["link"]["id"], id);
    assert_eq!(
        s.rpc(&admin, "FindLink", json!({"shortUrl": "nope"}))
            .status,
        400
    );
    s.ok(&admin, "ReviewLink", json!({"id": id, "block": true}));
    assert_eq!(s.visit("/scam", &[]).status, 403);
    let moved = json!({"id": id, "url": "https://fine.example/"});
    assert_eq!(s.ok(&ann, "UpdateLink", moved)["status"], "blocked");
    let blocked = s.ok(&ann, "ListLinks", json!({"status": "blocked"}));
    assert_eq!(blocked["links"].as_array().unwrap().len(), 1);
    assert_eq!(int(&s.ok(&ann, "GetOverview", json!({}))["blocked"]), 1);
    s.down();
    s.up();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        s.visit("/scam", &[]).status,
        403,
        "the scan leaves it alone"
    );
    s.ok(&admin, "ReviewLink", json!({"id": id}));
    assert_eq!(s.visit("/scam", &[]).status, 302);

    // A site, with the links there are.
    let rule = |rule: &str| {
        s.ok(
            &admin,
            "SetSite",
            json!({"host": "https://Pages.example/x", "rule": rule}),
        );
    };
    rule("block");
    eventually("its links are blocked", || {
        s.visit("/other", &[]).status == 403
    });
    let sites = s.ok(&admin, "GetSafety", json!({}))["sites"].clone();
    assert_eq!(sites[0]["host"], "pages.example");
    rule("");
    eventually("its links work", || s.visit("/other", &[]).status == 302);
    assert_eq!(
        s.rpc(&admin, "SetSite", json!({"host": "com", "rule": "block"}))
            .status,
        400
    );

    // An account, with its links, sessions and keys.
    let key = s.ok(&ann, "CreateApiKey", json!({"name": "x"}))["secret"].clone();
    let key = key.as_str().unwrap();
    let suspend = |on: bool| {
        s.ok(
            &admin,
            "SuspendAccount",
            json!({"userId": found["ownerId"], "suspend": on}),
        );
    };
    let sign_in = || {
        s.rpc(
            "",
            "SignIn",
            json!({"email": "ann@example.com", "password": "correct horse"}),
        )
    };
    suspend(true);
    assert_eq!(s.visit("/other", &[]).status, 403);
    assert_eq!(s.rpc(&ann, "GetAccount", json!({})).status, 401);
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 401);
    assert_eq!(sign_in().status, 403);
    let gone = s.ok(&admin, "GetSafety", json!({}))["suspended"][0].clone();
    assert_eq!(
        (&gone["email"], int(&gone["links"])),
        (&json!("ann@example.com"), 2)
    );
    suspend(false);
    assert_eq!(s.visit("/other", &[]).status, 302);
    assert_eq!(
        (
            sign_in().status,
            s.rest(key, "GET", "/api/v1/links", None).status
        ),
        (200, 200)
    );
    let me = json!({"userId": "1", "suspend": true});
    assert_eq!(s.rpc(&admin, "SuspendAccount", me).status, 404, "no admin");
}

/// Add someone; returns them and their cookie.
fn add(s: &Server, admin: &str, email: &str, role: &str) -> (Value, String) {
    let made = s.ok(admin, "AddUser", json!({"email": email, "role": role}));
    let first = json!({"email": email, "password": made["password"]});
    let a = s.rpc("", "SignIn", first);
    assert_eq!((a.status, &a.json()["role"]), (200, &json!(role)), "{a:?}");
    (made["user"].clone(), cookie(&a))
}

fn codes(s: &Server, who: &str) -> Vec<String> {
    let list = s.ok(who, "ListLinks", json!({}));
    let all = list["links"].as_array().cloned().unwrap_or_default();
    let code = |l: &Value| l["code"].as_str().unwrap().to_owned();
    all.iter().map(code).collect()
}

#[test]
fn a_team_shares_its_links() {
    let s = Server::start(&[]);
    let (admin, ann) = (admin(&s), s.sign_up("ann@example.com"));
    let (_, op) = add(&s, &admin, "op@example.com", "operator");
    let (_, viewer) = add(&s, &admin, "viewer@example.com", "viewer");
    let theirs = s.shorten(&ann, "https://example.com/", "anns");
    let team = s.shorten(&admin, "https://example.com/", "admins");
    s.shorten(&op, "https://example.com/", "ops");
    let id = &team["id"];
    s.visit("/admins", &[("user-agent", LAPTOP)]);

    // Everyone in the team sees the same links and clicks. Someone who
    // signed up sees theirs, which the team does not.
    for who in [&admin, &op, &viewer] {
        assert_eq!(codes(&s, who), ["ops", "admins"]);
        s.ok(who, "GetLink", json!({"id": id}));
        s.ok(who, "GetQrCode", json!({"code": "admins"}));
        eventually("the click is counted", || {
            let o = s.ok(who, "GetOverview", json!({}));
            int(&s.ok(who, "GetStats", json!({"id": id}))["clicks"]) == 1
                && (int(&o["links"]), int(&o["clicks30d"])) == (2, 1)
        });
        let hers = json!({"id": theirs["id"]});
        for method in ["GetLink", "GetStats", "UpdateLink", "DeleteLink"] {
            let status = s.rpc(who, method, hers.clone()).status;
            assert!(matches!(status, 403 | 404), "{method}: {status}");
        }
    }
    assert_eq!(codes(&s, &ann), ["anns"]);
    assert_eq!(s.rpc(&ann, "GetLink", json!({"id": id})).status, 404);
    let by_clicks = s.ok(&viewer, "ListLinks", json!({"sort": "clicks", "limit": 1}));
    assert_eq!(by_clicks["links"][0]["code"], "admins");
    let rest = json!({"sort": "clicks", "limit": 1, "cursor": by_clicks["next"]});
    assert_eq!(s.ok(&viewer, "ListLinks", rest)["links"][0]["code"], "ops");

    // A viewer changes nothing.
    let url = "https://example.com/new";
    for (method, body) in [
        ("ShortenLink", json!({"url": url})),
        ("ImportLinks", json!({"links": [{"url": url}]})),
        ("UpdateLink", json!({"id": id, "url": url})),
        ("DeleteLink", json!({"id": id})),
        ("RestoreLink", json!({"id": id})),
    ] {
        assert_eq!(s.rpc(&viewer, method, body).status, 403, "{method}");
    }

    // An operator changes and deletes what others made, and may use the
    // name again.
    s.ok(&op, "UpdateLink", json!({"id": id, "url": url}));
    assert_eq!(s.visit("/admins", &[]).location(), url);
    s.ok(&op, "DeleteLink", json!({"id": id}));
    assert_eq!(s.visit("/admins", &[]).status, 404);
    s.ok(&op, "RestoreLink", json!({"id": id}));
    s.ok(&op, "DeleteLink", json!({"id": id}));
    s.shorten(&op, "https://example.com/again", "admins");
    let name = json!({"url": url, "alias": "anns"});
    s.ok(&ann, "DeleteLink", json!({"id": theirs["id"]}));
    assert_eq!(
        s.rpc(&op, "ShortenLink", name).status,
        409,
        "not the team's"
    );

    // Neither manages the server.
    for who in [&op, &viewer] {
        for (method, body) in [
            ("GetServer", json!({})),
            ("GetSafety", json!({})),
            ("ListUsers", json!({})),
            (
                "AddUser",
                json!({"email": "x@example.com", "role": "viewer"}),
            ),
            ("UpdateUser", json!({"id": "1", "role": "viewer"})),
            ("RemoveUser", json!({"id": "1"})),
            ("RestoreUser", json!({"id": "1"})),
            ("ResetPassword", json!({"id": "1"})),
            ("AddDomain", json!({"host": "go.example.com"})),
            ("CheckDomain", json!({"id": "2"})),
            ("RemoveDomain", json!({"id": "2"})),
            ("CreateWebhook", json!({"url": "https://example.com"})),
            ("ListWebhooks", json!({})),
            ("ListDeliveries", json!({})),
        ] {
            assert_eq!(s.rpc(who, method, body).status, 403, "{method}");
        }
    }
}

#[test]
fn a_team_shares_its_domains_and_webhooks() {
    let records = Arc::new(Mutex::new(Vec::new()));
    let dns = dns(&records).to_string();
    let s = Server::start(&[("DNS_SERVER", &dns), ("ALLOW_PRIVATE_WEBHOOKS", "1")]);
    let (first, ann) = (admin(&s), s.sign_up("ann@example.com"));
    let (_, second) = add(&s, &first, "second@example.com", "administrator");
    let (_, op) = add(&s, &first, "op@example.com", "operator");

    let host = json!({"host": "go.example.com"});
    let d = s.ok(&first, "AddDomain", host.clone());
    let value = d["recordValue"].as_str().unwrap().to_owned();
    records.lock().unwrap().push(value);
    let id = json!({"id": d["id"]});
    assert_eq!(s.ok(&second, "CheckDomain", id.clone())["verified"], true);
    assert_eq!(s.rpc(&second, "AddDomain", host).status, 400, "there");
    let link = json!({"url": "https://example.com/", "alias": "ours", "host": "go.example.com"});
    assert_eq!(s.rpc(&ann, "ShortenLink", link.clone()).status, 400);
    let l = s.ok(&op, "ShortenLink", link);
    assert_eq!(l["shortUrl"], "http://go.example.com/ours");
    assert_eq!(
        s.ok(&op, "ListDomains", json!({}))["domains"][0]["id"],
        d["id"]
    );
    assert!(
        s.ok(&ann, "ListDomains", json!({}))
            .get("domains")
            .is_none()
    );
    s.ok(&op, "DeleteLink", json!({"id": l["id"]}));
    s.ok(&second, "RemoveDomain", id);

    // An administrator's webhook tells of an operator's link, once.
    let ((url, got), (own, hers)) = (receiver(204), receiver(204));
    s.ok(&first, "CreateWebhook", json!({"url": url}));
    s.ok(&ann, "CreateWebhook", json!({"url": own}));
    assert_eq!(
        s.rpc(&second, "CreateWebhook", json!({"url": url})).status,
        400
    );
    s.shorten(&op, "https://example.com", "hot");
    for _ in 0..100 {
        s.visit("/hot", &[("user-agent", LAPTOP)]);
    }
    let (_, body) = got.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(body.contains("link.milestone"), "{body}");
    let sent = s.ok(&second, "ListDeliveries", json!({}));
    assert_eq!(sent["deliveries"].as_array().unwrap().len(), 1);
    assert!(hers.try_recv().is_err(), "a member's webhook is for theirs");
    let hook = s.ok(&second, "ListWebhooks", json!({}))["webhooks"][0]["id"].clone();
    s.ok(&second, "DeleteWebhook", json!({"id": hook}));
}

#[test]
fn users_are_managed() {
    let s = Server::start(&[]);
    let admin = admin(&s);
    let ann = s.sign_up("ann@example.com");
    let anns = s.shorten(&ann, "https://example.com/", "anns");
    for (body, wrong) in [
        (json!({"email": "x", "role": "viewer"}), "email"),
        (json!({"email": "x@example.com"}), "Choose"),
        (json!({"email": "x@example.com", "role": "admin"}), "Choose"),
    ] {
        let a = s.rpc(&admin, "AddUser", body);
        assert!(a.status == 400 && a.text.contains(wrong), "{a:?}");
    }
    let (bob, bobs) = add(&s, &admin, "Bob@example.com", "operator");
    let id = &bob["id"];
    let twice = json!({"email": "bob@EXAMPLE.com", "role": "viewer"});
    assert_eq!(s.rpc(&admin, "AddUser", twice.clone()).status, 409);
    s.shorten(&bobs, "https://example.com/", "bobs");

    let users = |input: Value| {
        let page = s.ok(&admin, "ListUsers", input);
        let all = page["users"].as_array().cloned().unwrap_or_default();
        let who = |u: &Value| u["email"].as_str().unwrap().to_owned();
        let all: Vec<String> = all.iter().map(who).collect();
        (all, page["next"].as_str().unwrap_or_default().to_owned())
    };
    let (all, next) = users(json!({}));
    assert_eq!(
        all,
        ["admin@example.com", "Bob@example.com", "ann@example.com"]
    );
    assert_eq!(next, "");
    assert_eq!(users(json!({"query": "BOB"})).0, ["Bob@example.com"]);
    let (mut seen, mut cursor) = (Vec::new(), String::new());
    loop {
        let (page, next) = users(json!({"limit": 1, "cursor": cursor}));
        seen.extend(page);
        if next.is_empty() {
            break;
        }
        cursor = next;
    }
    assert_eq!(seen, all);
    assert_eq!(
        s.rpc(&admin, "ListUsers", json!({"cursor": "x"})).status,
        400
    );

    // A role holds at once, in the sessions there are.
    let role =
        |id: &Value, role: &str| s.rpc(&admin, "UpdateUser", json!({"id": id, "role": role}));
    let now = role(id, "viewer").json();
    assert_eq!((&now["role"], int(&now["links"])), (&json!("viewer"), 1));
    let link = json!({"url": "https://example.com"});
    assert_eq!(s.rpc(&bobs, "ShortenLink", link.clone()).status, 403);
    assert_eq!(role(id, "operator").status, 200);
    assert_eq!(s.rpc(&bobs, "ShortenLink", link).status, 200);
    // A member who joins brings their links, and takes them along.
    let find =
        |who: &str| s.ok(&admin, "ListUsers", json!({"query": who}))["users"][0]["id"].clone();
    let ann_id = find("ann@");
    assert_eq!(role(&ann_id, "viewer").status, 200);
    assert!(codes(&s, &bobs).contains(&"anns".to_owned()));
    assert!(codes(&s, &ann).contains(&"bobs".to_owned()));
    assert_eq!(role(&ann_id, "member").status, 200);
    assert!(!codes(&s, &bobs).contains(&"anns".to_owned()));
    assert_eq!(codes(&s, &ann), ["anns"]);

    // A new password ends the sessions and the old password.
    let new = s.ok(&admin, "ResetPassword", json!({"id": id}))["password"].clone();
    assert_eq!(s.rpc(&bobs, "GetAccount", json!({})).status, 401);
    let a = s.rpc(
        "",
        "SignIn",
        json!({"email": "bob@example.com", "password": new}),
    );
    let bobs = cookie(&a);

    // Removed: no way in, but the team keeps the links.
    let key = s.ok(&bobs, "CreateApiKey", json!({"name": "x"}))["secret"].clone();
    let key = key.as_str().unwrap();
    s.ok(&admin, "RemoveUser", json!({"id": id}));
    assert_eq!(s.rpc(&bobs, "GetAccount", json!({})).status, 401);
    let sign_in = json!({"email": "bob@example.com", "password": new});
    assert_eq!(s.rpc("", "SignIn", sign_in.clone()).status, 401);
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 401);
    assert_eq!(s.visit("/bobs", &[]).status, 302);
    assert!(codes(&s, &admin).contains(&"bobs".to_owned()));
    assert_eq!(users(json!({"query": "bob"})).0.len(), 0);
    let sign_up = json!({"email": "bob@example.com", "password": "correct horse"});
    assert_eq!(s.rpc("", "SignUp", sign_up).status, 409);
    for (method, body) in [
        ("RemoveUser", json!({"id": id})),
        ("ResetPassword", json!({"id": id})),
        ("UpdateUser", json!({"id": id, "role": "administrator"})),
    ] {
        assert_eq!(s.rpc(&admin, method, body).status, 404, "{method}");
    }
    s.ok(&admin, "RestoreUser", json!({"id": id}));
    assert_eq!(s.rpc("", "SignIn", sign_in.clone()).status, 200);
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 200);
    assert_eq!(s.rpc(&admin, "RestoreUser", json!({"id": id})).status, 404);

    // Added again, it is a fresh start: the old password and keys end.
    s.ok(&admin, "RemoveUser", json!({"id": id}));
    let back = s.ok(&admin, "AddUser", twice);
    assert_eq!(
        (&back["user"]["id"], &back["user"]["role"]),
        (id, &json!("viewer"))
    );
    assert_eq!(s.rpc("", "SignIn", sign_in).status, 401);
    assert_eq!(s.rest(key, "GET", "/api/v1/links", None).status, 401);

    // A member's links are theirs, so they are suspended instead.
    assert_eq!(
        s.rpc(&admin, "RemoveUser", json!({"id": ann_id})).status,
        409
    );
    let suspend = |on: bool| {
        let who = json!({"userId": ann_id, "suspend": on});
        s.ok(&admin, "SuspendAccount", who);
    };
    suspend(true);
    assert_eq!(role(&ann_id, "viewer").status, 409);
    let listed = s.ok(&admin, "ListUsers", json!({"query": "ann@"}));
    assert_eq!(listed["users"][0]["suspended"], true);
    suspend(false);
    assert_eq!(s.ok("", "GetSite", json!({}))["allowSignUp"], true);
    s.ok(&admin, "ReviewLink", json!({"id": anns["id"]}));
}

#[test]
fn there_is_always_an_administrator() {
    let s = Server::start(&[]);
    let first = admin(&s);
    let (user, second) = add(&s, &first, "second@example.com", "administrator");
    let me = json!({"id": "1"});
    for (method, body) in [
        ("UpdateUser", json!({"id": "1", "role": "viewer"})),
        ("RemoveUser", me.clone()),
        ("ResetPassword", me.clone()),
    ] {
        assert_eq!(s.rpc(&first, method, body).status, 409, "{method}");
    }
    // Two who remove each other at once leave one.
    let statuses = std::thread::scope(|t| {
        let one = t.spawn(|| {
            s.rpc(&first, "RemoveUser", json!({"id": user["id"]}))
                .status
        });
        let two = t.spawn(|| s.rpc(&second, "RemoveUser", me).status);
        [one.join().unwrap(), two.join().unwrap()]
    });
    let done = statuses.iter().filter(|s| **s == 200).count();
    assert_eq!(done, 1, "{statuses:?}");
    let left = [&first, &second]
        .iter()
        .filter(|who| s.rpc(who, "ListUsers", json!({})).status == 200)
        .count();
    assert_eq!(left, 1);
}

#[test]
fn keys_do_what_they_are_for() {
    let s = Server::start(&[]);
    let first = admin(&s);
    let (_, viewer) = add(&s, &first, "viewer@example.com", "viewer");
    let make = |who: &str, permissions: Value| {
        let body = json!({"name": "x", "permissions": permissions});
        s.rpc(who, "CreateApiKey", body)
    };
    let key = |who: &str, permissions: Value| {
        let made = make(who, permissions).json();
        (
            made["secret"].as_str().unwrap().to_owned(),
            made["key"].clone(),
        )
    };
    let (links, made) = key(&first, json!([]));
    assert_eq!(made["permissions"], json!(["links"]));
    let (users, made) = key(&first, json!(["metrics", "users"]));
    assert_eq!(made["permissions"], json!(["users", "metrics"]));
    assert_eq!(
        s.ok(&first, "ListApiKeys", json!({}))["keys"][0]["permissions"],
        json!(["users", "metrics"])
    );
    assert_eq!(make(&first, json!(["everything"])).status, 400);
    assert_eq!(make(&viewer, json!(["users"])).status, 403);

    // Each opens its own calls and no others.
    assert_eq!(s.rest(&links, "GET", "/api/v1/users", None).status, 403);
    assert_eq!(s.rest(&users, "GET", "/api/v1/links", None).status, 403);
    // A viewer's key only reads.
    let (reads, _) = key(&viewer, json!(["links"]));
    let new = json!({"url": "https://example.com"});
    assert_eq!(s.rest(&reads, "GET", "/api/v1/links", None).status, 200);
    let a = s.rest(&reads, "POST", "/api/v1/links", Some(new.clone()));
    assert_eq!(a.status, 403);

    let rest = |method: &str, path: &str, body: Option<Value>| {
        s.rest(&users, method, &format!("/api/v1/users{path}"), body)
    };
    let a = rest(
        "POST",
        "",
        Some(json!({"email": "bob@example.com", "role": "operator"})),
    );
    assert_eq!(a.status, 201, "{a:?}");
    let bob = a.json();
    let path = format!("/{}", bob["user"]["id"]);
    assert_eq!(
        (
            &bob["user"]["role"],
            &bob["user"]["links"],
            &bob["user"]["suspended"]
        ),
        (&json!("operator"), &json!(0), &json!(false))
    );
    let page = rest("GET", "?query=bob&limit=5", None).json();
    assert_eq!(
        (&page["users"][0], &page["next"]),
        (&bob["user"], &json!(""))
    );
    let a = rest("PATCH", &path, Some(json!({"role": "viewer"})));
    assert_eq!((a.status, &a.json()["role"]), (200, &json!("viewer")));
    let a = rest("POST", &format!("{path}/password"), None);
    assert_eq!(a.status, 201, "{a:?}");
    assert_eq!(a.json()["password"].as_str().unwrap().len(), 16);
    assert_eq!(rest("DELETE", &path, None).status, 200);
    let a = rest("POST", &format!("{path}/restore"), None);
    assert_eq!(a.status, 201, "{a:?}");

    // None touches an administrator, so a leaked one cannot take over.
    let boss = json!({"email": "boss@example.com", "role": "administrator"});
    assert_eq!(rest("POST", "", Some(boss)).status, 403);
    let up = json!({"role": "administrator"});
    assert_eq!(rest("PATCH", &path, Some(up)).status, 403);
    let (second, _) = add(&s, &first, "second@example.com", "administrator");
    let second = format!("/{}", int(&second["id"]));
    let down = json!({"role": "viewer"});
    assert_eq!(rest("PATCH", &second, Some(down)).status, 403);
    assert_eq!(rest("DELETE", &second, None).status, 403);
    assert_eq!(
        rest("POST", &format!("{second}/password"), None).status,
        403
    );

    // One made by someone who is no longer an administrator opens nothing.
    let (other, other_cookie) = add(&s, &first, "third@example.com", "administrator");
    let (theirs, _) = key(&other_cookie, json!(["users"]));
    assert_eq!(s.rest(&theirs, "GET", "/api/v1/users", None).status, 200);
    let down = json!({"id": other["id"], "role": "operator"});
    s.ok(&first, "UpdateUser", down);
    assert_eq!(s.rest(&theirs, "GET", "/api/v1/users", None).status, 403);
}

#[test]
fn accounts_from_before_roles_keep_what_they_had() {
    let mut s = Server::fresh(&[]);
    s.down();
    let data = s.dir.path().join("data");
    std::fs::remove_dir_all(&data).unwrap();
    std::fs::create_dir(&data).unwrap();
    let db = rusqlite::Connection::open(data.join("short.db")).unwrap();
    for sql in [
        include_str!("../migrations/001_init.sql"),
        include_str!("../migrations/002_admin.sql"),
        include_str!("../migrations/003_safety.sql"),
        "PRAGMA user_version = 3;
         INSERT INTO domains (id, host, token) VALUES (1, '', '');
         INSERT INTO users (id, email, password_hash, created_at, is_admin) VALUES
           (1, 'admin@example.com', '', 1, 1), (2, 'ann@example.com', '', 1, 0), (3, 'bob@example.com', '', 1, 0);
         INSERT INTO links (domain_id, code, target_url, user_id, created_at) VALUES
           (1, 'admins', 'https://example.com/', 1, 1), (1, 'anns', 'https://example.com/', 2, 1);",
    ] {
        db.execute_batch(sql).unwrap();
    }
    for (user, secret) in [(1, "sk_admin"), (2, "sk_ann"), (3, "sk_bob")] {
        let hash = short::usecase::sha256(secret);
        let sql = "INSERT INTO api_keys (user_id, name, prefix, key_hash, created_at) VALUES (?1, 'old', 'sk_', ?2, 1)";
        db.execute(sql, rusqlite::params![user, hash]).unwrap();
    }
    drop(db);
    s.up();

    let sees = |key: &str| {
        let list = s.rest(key, "GET", "/api/v1/links", None).json();
        let codes = list["links"].as_array().unwrap().iter();
        codes
            .map(|l| l["code"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(sees("sk_admin"), ["admins"]);
    assert_eq!(sees("sk_ann"), ["anns"]);
    assert_eq!(sees("sk_bob"), Vec::<String>::new());
    let new = json!({"url": "https://example.com"});
    assert_eq!(
        s.rest("sk_ann", "POST", "/api/v1/links", Some(new)).status,
        201
    );
    // Not even an administrator's old key may do more than it could.
    assert_eq!(s.rest("sk_admin", "GET", "/api/v1/users", None).status, 403);
}

/// A Safe Browsing that takes calls and never answers.
fn silent_proxy() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || listener.incoming().collect::<Vec<_>>());
    url
}

#[test]
fn links_can_be_made_while_safe_browsing_hangs() {
    let proxy = silent_proxy();
    let s = Server::start(&[("SAFE_BROWSING_KEY", "key"), ("HTTPS_PROXY", &proxy)]);
    let ann = s.sign_up("ann@example.com");
    let links: Vec<Value> = (0..200)
        .map(|i| json!({"url": format!("https://example.com/{i}"), "alias": format!("imp-{i}")}))
        .collect();
    let start = std::time::Instant::now();
    let done = s.ok(&ann, "ImportLinks", json!({"links": links}));
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    assert_eq!(done["rows"].as_array().unwrap().len(), 200);
}

#[test]
fn a_blocked_link_stays_blocked_while_safe_browsing_is_away() {
    let mut s = Server::start(&[
        ("SAFE_BROWSING_KEY", "key"),
        ("HTTPS_PROXY", "http://127.0.0.1:1"),
    ]);
    let ann = s.sign_up("ann@example.com");
    let l = s.shorten(&ann, "https://malware.example/", "bad");
    s.down();
    rusqlite::Connection::open(s.dir.path().join("data/short.db"))
        .unwrap()
        .execute("UPDATE links SET is_blocked = 1", [])
        .unwrap();
    s.up();
    // The scan at the start is over long before this.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(s.visit("/bad", &[]).status, 403);
    let moved = json!({"id": l["id"], "url": "https://malware.example/2"});
    assert_eq!(s.ok(&ann, "UpdateLink", moved)["status"], "blocked");
}

#[test]
fn only_accounts_shorten_links() {
    let s = Server::start(&[]);
    for body in [
        json!({"url": "https://example.com"}),
        json!({"url": "https://example.com", "password": "x"}),
    ] {
        assert_eq!(s.rpc("", "ShortenLink", body).status, 401);
    }
}

#[test]
fn limits() {
    let s = Server::start(&[]);
    let guess = || {
        s.rpc(
            "",
            "SignIn",
            json!({"email": "a@example.com", "password": "x"}),
        )
        .status
    };
    assert_eq!(
        (0..10).map(|_| guess()).collect::<HashSet<_>>(),
        HashSet::from([401])
    );
    // A slow machine may earn another try or two meanwhile.
    assert!((0..5).any(|_| guess() == 429));
}

#[test]
fn backup() {
    let mut s = Server::start(&[]);
    let ann = s.sign_up("ann@example.com");
    s.shorten(&ann, "https://example.com", "keep");
    s.visit("/keep", &[("user-agent", LAPTOP)]);
    let to = |name: &str| s.dir.path().join(name);
    let run = |mut c: Command, to: &std::path::Path| {
        let out = c.arg("backup").arg(to).output().unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    };
    let (ok, said) = run(s.command(), &to("live"));
    assert!(ok && said.contains("click history was left out"), "{said}");
    assert!(to("live").join("short.db").exists() && !to("live").join("clicks").exists());
    assert!(
        !run(s.command(), &to("live")).0,
        "a backup is never overwritten"
    );
    let (live, full) = (to("live"), to("full"));
    s.down();
    let (ok, said) = run(s.command(), &full);
    assert!(ok && said.contains("Copied everything"), "{said}");

    // Both can be started from.
    s.set("DATA_DIR", full.to_str().unwrap());
    s.up();
    let l = s.ok(&ann, "ListLinks", json!({}))["links"][0].clone();
    assert_eq!((l["code"].as_str(), int(&l["clicks"])), (Some("keep"), 1));
    assert_eq!(
        int(&s.ok(&ann, "GetStats", json!({"id": l["id"]}))["clicks"]),
        1
    );
    s.down();
    s.set("DATA_DIR", live.to_str().unwrap());
    s.up();
    assert_eq!(s.visit("/keep", &[]).status, 302);
}

#[test]
fn mistakes_in_the_configuration_are_explained() {
    let out = Command::new(env!("CARGO_BIN_EXE_short"))
        .env("BASE_URL", "nonsense")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("BASE_URL must be"));
}
