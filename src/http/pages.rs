//! The pages visitors of short links see when there is no redirect. They
//! are plain HTML, so they work anywhere and load at once.

use kinetio_http::{Response, StatusCode};

use crate::usecase::ports::LinkRow;

const STYLE: &str = include_str!("pages.css");

/// No scripts, no other sites. `form-action` is left out on purpose:
/// browsers would apply it to the redirect after the password form too.
const POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'";

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn page(status: StatusCode, title: &str, content: &str) -> Response {
    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>{title}</title>\n<style>{STYLE}</style>\n\
         </head>\n<body>\n<main>\n{content}\n</main>\n</body>\n</html>\n"
    );
    Response::new(status)
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-store")
        .header("content-security-policy", POLICY)
        .header("referrer-policy", "no-referrer")
        .body(html)
}

const GONE: StatusCode = match StatusCode::from_u16(410) {
    Some(s) => s,
    None => StatusCode::NOT_FOUND,
};

fn dead_end(status: StatusCode, link: &str, title: &str, text: &str) -> Response {
    let link = escape(link);
    page(
        status,
        title,
        &format!("<p class=\"dead\">{link}</p>\n<h1>{title}</h1>\n<p class=\"text\">{text}</p>"),
    )
}

/// There is no such link.
pub fn missing(link: &str) -> Response {
    dead_end(
        StatusCode::NOT_FOUND,
        link,
        "There\u{2019}s no link here",
        "It may have been deleted, or the address has a typing mistake. Check it against the message you got.",
    )
}

/// The link ended at `at`.
pub fn expired(link: &str, at: i64, now: i64) -> Response {
    dead_end(
        GONE,
        link,
        &format!("This link stopped working on {}", day(at, now)),
        "Its owner set an end date. Ask the person who sent it to you for a new one.",
    )
}

/// The link leads somewhere bad.
pub fn blocked(link: &str) -> Response {
    dead_end(
        StatusCode::FORBIDDEN,
        link,
        "We blocked this link",
        "The page it leads to was reported as unsafe. If someone sent it to you, don\u{2019}t reply with any \
         personal details.",
    )
}

/// Something went wrong here.
pub fn failed(link: &str) -> Response {
    dead_end(
        StatusCode::SERVICE_UNAVAILABLE,
        link,
        "This link can\u{2019}t open right now",
        "Something went wrong on our side. Wait a minute, then try again.",
    )
}

/// Where a link leads, with a button to report it.
pub fn preview(link: &LinkRow, is_reported: bool) -> Response {
    let name = escape(&format!("{}/{}", link.host, link.code));
    let mut urls: Vec<&str> = link.urls().collect();
    urls.sort_unstable();
    urls.dedup();
    let leads = if link.password_hash.is_some() {
        // Its owner chose who may know.
        "<p class=\"text\">It asks for a password before it opens, so we can\u{2019}t show where it leads.</p>"
            .to_owned()
    } else {
        let intro = if urls.len() == 1 {
            "It leads to:"
        } else {
            "It leads to one of these, depending on the visitor:"
        };
        let items: String = urls
            .iter()
            .map(|u| format!("<li>{}</li>\n", escape(u)))
            .collect();
        format!("<p class=\"text\">{intro}</p>\n<ul>\n{items}</ul>")
    };
    let report = if is_reported {
        "<p role=\"status\"><strong>Thank you. The people who run this site will look at it.</strong></p>".to_owned()
    } else {
        format!(
            "<form method=\"post\" action=\"/{}+\">\n<p class=\"text\">Does it ask for a password or card number, or \
             pretend to be someone else?</p>\n<button class=\"plain\">Report this link</button>\n</form>",
            escape(&link.code)
        )
    };
    page(
        StatusCode::OK,
        "Where this link leads",
        &format!(
            "<p class=\"link\">{name}</p>\n<h1>Where this link leads</h1>\n{leads}\n\
             <p><a class=\"button\" href=\"/{}\" rel=\"nofollow\">Open link</a></p>\n{report}",
            escape(&link.code)
        ),
    )
}

/// A report did not count.
pub fn not_reported(link: &str) -> Response {
    let link = escape(link);
    page(
        StatusCode::TOO_MANY_REQUESTS,
        "That wasn\u{2019}t reported",
        &format!(
            "<p class=\"link\">{link}</p>\n<h1>That wasn\u{2019}t reported</h1>\n\
             <p class=\"text\">You reported many links just now. Wait a minute, then try again.</p>"
        ),
    )
}

/// Why the password form is shown again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// It is shown for the first time.
    None,
    /// No password was entered.
    Empty,
    /// The password does not match.
    Wrong,
    /// There were too many tries.
    Locked,
    /// There were too many tries for all links together.
    Busy,
}

/// Ask for a link's password.
pub fn password(link: &str, problem: Problem) -> Response {
    let (status, message) = match problem {
        Problem::None => (StatusCode::OK, ""),
        Problem::Empty => (StatusCode::UNPROCESSABLE_ENTITY, "Enter the password."),
        Problem::Wrong => (
            StatusCode::FORBIDDEN,
            "That password doesn\u{2019}t match. Check it and try again.",
        ),
        Problem::Locked => (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many tries. You can try again in 15 minutes.",
        ),
        Problem::Busy => (
            StatusCode::TOO_MANY_REQUESTS,
            "Too many tries. Wait a minute, then try again.",
        ),
    };
    let off = if problem == Problem::Locked {
        " disabled"
    } else {
        ""
    };
    let invalid = if message.is_empty() {
        ""
    } else {
        " aria-invalid=\"true\""
    };
    page(
        status,
        "This link has a password",
        &format!(
            "<p class=\"link\">{}</p>\n<h1>This link has a password</h1>\n\
             <p class=\"text\">Ask the person who sent it to you.</p>\n\
             <form method=\"post\">\n<label for=\"password\">Password</label>\n\
             <input id=\"password\" name=\"password\" type=\"password\" maxlength=\"256\" autocomplete=\"off\" \
             aria-describedby=\"problem\"{invalid} autofocus{off}>\n\
             <p id=\"problem\" role=\"alert\">{message}</p>\n<button{off}>Open link</button>\n</form>\n\
             <p><a href=\"/{}+\">Report this link</a></p>",
            escape(link),
            escape(link.rsplit('/').next().unwrap_or_default())
        ),
    )
}

/// The UTC day of `at`, such as "Dec 20", with the year when it is not
/// this one.
fn day(at: i64, now: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let ((year, month, day), (this_year, ..)) = (date(at), date(now));
    let month = MONTHS.get(month - 1).copied().unwrap_or_default();
    if year == this_year {
        format!("{month} {day}")
    } else {
        format!("{month} {day}, {year}")
    }
}

/// The year, month and day of a time, by Howard Hinnant's algorithm.
fn date(secs: i64) -> (i64, usize, i64) {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, usize::try_from(month).unwrap_or(1), day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days() {
        // 2026-12-20 23:59:59 and 2027-01-01, UTC.
        assert_eq!(day(1_797_811_199, 1_797_811_199), "Dec 20");
        assert_eq!(day(1_797_811_199, 1_798_761_600), "Dec 20, 2026");
        assert_eq!(date(951_782_400), (2000, 2, 29));
        assert_eq!(date(0), (1970, 1, 1));
    }

    #[test]
    fn codes_are_escaped() {
        assert_eq!(escape("<a href='x\">&"), "&lt;a href=&#39;x&quot;&gt;&amp;");
    }
}
