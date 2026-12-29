//! The `short` command.

use std::path::Path;
use std::process::ExitCode;

use kakarot::{Error, Result};
use kinetio::signal::{Signal, block};
use short::app::{self, Shared};
use short::config::Config;
use short::data::private_folder;
use short::data::releases::why;
use short::data::store::Db;
use short::telemetry::Telemetry;
use short::updater;

const HELP: &str = "\
short: a URL shortener

Usage:
  short                 run the server
  short backup FOLDER   copy the data to a new folder
  short admin EMAIL     let an account change the server's settings
  short update          install the newest release, as root
  short update --check  say whether there is a newer release

`backup` copies the links, accounts and totals while the server runs. The
click history is copied only while the server is stopped.

`update` is for a server from the deb or rpm package. It installs a release
only when GitHub's signature proves that short's own repository built it.
The package backs up the database before it changes anything.

The server is configured with environment variables; see the README.
";

fn serve(config: Config) -> Result<()> {
    // Before any thread starts, so that every thread leaves the signals
    // to the runtime.
    block(&[Signal::Interrupt, Signal::Terminate]).map_err(Error::internal)?;
    let telemetry = Telemetry::start(config.otlp.as_deref())?;
    let (listen, site, workers) = (config.listen, config.site.clone(), config.workers);
    let shared = Shared::open(config)?;
    eprintln!(
        "short: listening on {listen} for {}",
        site.short_url(&site.host, "")
    );
    if let Some(code) = shared.setup_code() {
        // After the #, so that no proxy writes the code to its own log.
        eprintln!(
            "short: this server is new. Set it up at {}#{code}\n\
             short: or open /setup and enter the code {code}",
            site.short_url(&site.host, "setup")
        );
    }
    let result = kakarot::serve(workers, |core| match app::build(core, &shared) {
        Ok(app) => app,
        Err(e) => {
            eprintln!("short: {e}");
            std::process::exit(1);
        }
    });
    shared.close();
    telemetry.stop();
    result
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let to = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &to)?;
        } else {
            std::fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

fn backup(config: &Config, to: &Path) -> Result<()> {
    let failed = |e: std::io::Error| Error::internal_msg(format!("write {}: {e}", to.display()));
    if !config.database().exists() {
        return Err(Error::internal_msg(format!(
            "there is no data in {}",
            config.data.display()
        )));
    }
    // Opening the history proves that no server has it open, and closing
    // it writes out what was only in its log.
    let stopped = short::data::clicks::Clicks::open(&config.clicks())
        .map(drop)
        .is_ok();
    // A new folder, so that no backup overwrites another.
    if to.exists() {
        return Err(failed(std::io::ErrorKind::AlreadyExists.into()));
    }
    private_folder(to).map_err(failed)?;
    Db::backup(&config.database(), &to.join("short.db"))?;
    if stopped {
        copy_folder(&config.clicks(), &to.join("clicks")).map_err(failed)?;
        println!("Copied everything to {}.", to.display());
    } else {
        println!(
            "Copied the links and accounts to {}. The server is running, so the click history was left out; \
             stop it to copy that too.",
            to.display()
        );
    }
    Ok(())
}

fn admin(config: &Config, email: &str) -> Result<()> {
    if config.database().exists() && Db::make_admin(&config.database(), email)? {
        println!("{email} can now change the server\u{2019}s settings.");
        return Ok(());
    }
    Err(Error::internal_msg(format!(
        "there is no account {email} in {}",
        config.data.display()
    )))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let config = || Config::read(|name| std::env::var(name).ok());
    let result = match args.as_slice() {
        [] => config().and_then(serve),
        ["backup", to] => config().and_then(|c| backup(&c, Path::new(to))),
        ["admin", email] => config().and_then(|c| admin(&c, email)),
        ["update"] => config().and_then(|c| updater::run(&c)),
        ["update", "--check"] => config().and_then(|c| updater::check(&c)),
        ["help" | "--help" | "-h"] => {
            print!("{HELP}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("short {}", short::VERSION);
            Ok(())
        }
        _ => {
            eprint!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("short: {}", why(&e));
            ExitCode::FAILURE
        }
    }
}
