use std::io::{BufRead, IsTerminal};
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use folio_protocol::api::Role;
use folio_protocol::{API_PREFIX, PROTOCOL_VERSION};
use folio_server::config::CONFIG_FILE;
use folio_server::{Config, Db, State, accounts, backup, invites, people, workspaces};

#[derive(Parser)]
#[command(
    name = "folio-server",
    version,
    about = "Self-hosted sync server for Folio"
)]
struct Cli {
    #[arg(long, env = "FOLIO_DATA", default_value = "folio-data", global = true)]
    data: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Run the server")]
    Serve,
    #[command(about = "Create the data folder and its folio.toml")]
    Init {
        #[arg(long, help = "The address people use, like https://notes.example.com")]
        public_url: Option<String>,
        #[arg(long, help = "The address and port to listen on")]
        listen: Option<String>,
        #[arg(
            long,
            conflicts_with = "public_url",
            help = "Serve the computers on this network directly, over HTTPS with the server's own certificate"
        )]
        lan: bool,
    },
    #[command(about = "Print the address to paste into Folio's Add a server")]
    Address,
    #[command(subcommand, about = "Add, list and change accounts")]
    User(UserCommand),
    #[command(about = "Make an invite link")]
    Invite {
        #[arg(
            long,
            help = "Workspace id or name; leave out to invite someone to make an account only"
        )]
        workspace: Option<String>,
        #[arg(long, default_value = "editor", value_parser = parse_role)]
        role: Role,
        #[arg(long, default_value_t = 1)]
        uses: u32,
        #[arg(long, default_value_t = invites::DEFAULT_DAYS)]
        days: u32,
    },
    #[command(about = "Write a .tar.gz of the database and attachments")]
    Backup {
        #[arg(long, default_value = "backups")]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum UserCommand {
    #[command(about = "Add an account")]
    Add {
        username: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, help = "Read the password from the first line of standard input")]
        password_stdin: bool,
    },
    #[command(about = "List accounts")]
    List,
    #[command(about = "Let an account manage the server's people from the app")]
    Admin {
        username: String,
        #[arg(long, help = "Take it away instead")]
        remove: bool,
    },
    #[command(about = "Set a new password and sign the account out everywhere")]
    Passwd {
        username: String,
        #[arg(long)]
        password_stdin: bool,
    },
}

fn parse_role(s: &str) -> Result<Role, String> {
    Role::parse(s).ok_or_else(|| "use owner, editor or viewer".into())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "folio_server=info".into()),
        )
        .init();

    match cli.command {
        Command::Serve => serve(&cli.data),
        Command::Init {
            public_url,
            listen,
            lan,
        } => init(&cli.data, public_url, listen, lan),
        Command::Address => {
            println!("{}", link(&cli.data, &Config::load(&cli.data)?, "")?);
            Ok(())
        }
        Command::User(command) => user(&cli.data, command),
        Command::Invite {
            workspace,
            role,
            uses,
            days,
        } => invite(&cli.data, workspace, role, uses, days),
        Command::Backup { out } => {
            let archive = backup::backup(&cli.data, &out)?;
            println!("{}", archive.display());
            Ok(())
        }
    }
}

fn serve(data: &Path) -> anyhow::Result<()> {
    let config = Config::load(data)?;
    let state = State::open(data, config.clone())
        .with_context(|| format!("could not open the data folder {}", data.display()))?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&config.listen)
            .await
            .with_context(|| format!("could not listen on {}", config.listen))?;
        tracing::info!(
            "folio-server {} (protocol v{PROTOCOL_VERSION}, API {API_PREFIX}) listening on {}, public address {}",
            env!("CARGO_PKG_VERSION"),
            config.listen,
            config.base_url(),
        );
        if let Some(pin) = state.pin() {
            tracing::info!("certificate fingerprint {pin}");
            tracing::info!(
                "people add this server in Folio with: {}",
                state.link("")
            );
        }
        folio_server::serve(listener, state, shutdown_signal()).await?;
        tracing::info!("stopped");
        Ok(())
    })
}

async fn shutdown_signal() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("signal handlers can be installed");
        tokio::select! {
            _ = interrupt => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = interrupt.await;
    }
}

fn init(
    data: &Path,
    public_url: Option<String>,
    listen: Option<String>,
    lan: bool,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(data)?;
    let path = data.join(CONFIG_FILE);
    if path.exists() {
        println!("{} already exists; leaving it as it is.", path.display());
    } else {
        let defaults = Config::default();
        let default_listen = if lan { LAN_LISTEN } else { &defaults.listen };
        let mut config = Config {
            public_url,
            listen: listen.unwrap_or_else(|| default_listen.to_owned()),
            self_signed_tls: lan,
            ..defaults
        };
        config.check()?;
        std::fs::write(&path, config.to_toml())?;
        println!("Wrote {}", path.display());
    }
    open_db(data)?;
    let config = Config::load(data)?;
    println!("Data folder ready: {}", data.display());
    if config.self_signed_tls {
        println!(
            "\nPeople on this network add the server in Folio with this address:\n  {}\n\nIt ends in the fingerprint of the server's own certificate, so Folio can tell it's really this computer. \
             `folio-server address` prints it again.",
            link(data, &config, "")?
        );
    }
    println!(
        "\nNext:\n  folio-server user add <username>      make your account\n  folio-server serve                    start the server"
    );
    Ok(())
}

const LAN_LISTEN: &str = "0.0.0.0:8443";

fn link(data: &Path, config: &Config, path: &str) -> anyhow::Result<String> {
    let base = config.base_url();
    if !config.self_signed_tls {
        return Ok(format!("{base}{path}"));
    }
    let identity = folio_server::tls::load_or_create(data)?;
    Ok(format!("{base}{path}#pin={}", identity.pin))
}

fn open_db(data: &Path) -> anyhow::Result<Db> {
    std::fs::create_dir_all(data)?;
    Db::open(data.join(folio_server::DATABASE_FILE))
        .with_context(|| format!("could not open the database in {}", data.display()))
}

fn user(data: &Path, command: UserCommand) -> anyhow::Result<()> {
    let db = open_db(data)?;
    match command {
        UserCommand::Add {
            username,
            name,
            password_stdin,
        } => {
            let username = accounts::normalize_username(&username).map_err(api)?;
            let name = accounts::normalize_name(name.as_deref(), &username).map_err(api)?;
            let password = read_password(password_stdin)?;
            let hash = accounts::hash_password(&password)?;
            let user = db
                .with(|c| accounts::insert_user(c, &username, &name, &hash))
                .map_err(api)?;
            println!("Added {} ({})", user.username, user.name);
            if db.with(|c| people::make_first_admin(c, &user.id))? {
                println!("This account can manage the server's people from Folio's settings.");
            }
        }
        UserCommand::Admin { username, remove } => {
            let username = username.trim().to_lowercase();
            if !db.with(|c| people::set_admin(c, &username, !remove))? {
                bail!("there's no account called {username}");
            }
            println!(
                "{username} {} manage the server's people.",
                if remove { "can no longer" } else { "can now" }
            );
        }
        UserCommand::List => {
            let users = db.with(|c| accounts::list_users(c))?;
            if users.is_empty() {
                println!("No accounts yet. Add one with: folio-server user add <username>");
            }
            for (user, created) in users {
                println!(
                    "{:<24} {:<32} since {}",
                    user.username,
                    user.name,
                    &folio_core::time::format_iso(created)[..10]
                );
            }
        }
        UserCommand::Passwd {
            username,
            password_stdin,
        } => {
            let username = username.trim().to_lowercase();
            let password = read_password(password_stdin)?;
            let hash = accounts::hash_password(&password)?;
            if !db.with(|c| accounts::set_password(c, &username, &hash))? {
                bail!("there's no account called {username}");
            }
            println!("Changed the password for {username} and signed it out everywhere.");
        }
    }
    Ok(())
}

fn read_password(from_stdin: bool) -> anyhow::Result<String> {
    let password = if from_stdin || !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        line.trim_end_matches(['\r', '\n']).to_owned()
    } else {
        let first = rpassword::prompt_password("Password: ")?;
        accounts::check_password(&first).map_err(api)?;
        let again = rpassword::prompt_password("Same password again: ")?;
        if first != again {
            bail!("the passwords don't match");
        }
        first
    };
    accounts::check_password(&password).map_err(api)?;
    Ok(password)
}

fn invite(
    data: &Path,
    workspace: Option<String>,
    role: Role,
    uses: u32,
    days: u32,
) -> anyhow::Result<()> {
    if !(1..=invites::MAX_USES).contains(&uses) || !(1..=invites::MAX_DAYS).contains(&days) {
        bail!(
            "invites last 1 to {} days and can be used 1 to {} times",
            invites::MAX_DAYS,
            invites::MAX_USES
        );
    }
    let config = Config::load(data)?;
    let db = open_db(data)?;
    let target = match &workspace {
        None => None,
        Some(wanted) => {
            let found = db.with(|c| workspaces::find(c, wanted))?;
            match found.as_slice() {
                [] => bail!("there's no workspace with the id or name {wanted}"),
                [one] => Some(one.clone()),
                many => bail!(
                    "{} workspaces are called {wanted}; use one of these ids: {}",
                    many.len(),
                    many.iter()
                        .map(|w| w.0.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        }
    };
    let (_, code, _) = db.with(|c| {
        invites::create(
            c,
            target.as_ref().map(|(id, _)| (id.as_str(), role)),
            None,
            uses,
            days,
        )
    })?;
    if config.public_url.is_none() && !config.self_signed_tls {
        eprintln!("public_url isn't set in {CONFIG_FILE}, so this link uses the listen address.");
    }
    match &target {
        Some((_, name)) => println!("Invite to {name} as {}:", role.as_str()),
        None => println!("Invite to make an account:"),
    }
    println!(
        "{}\n(valid for {days} days, {uses} use{})",
        link(data, &config, &format!("/invite/{code}"))?,
        if uses == 1 { "" } else { "s" }
    );
    Ok(())
}

fn api(error: folio_server::ApiError) -> anyhow::Error {
    anyhow::anyhow!(error.message)
}
