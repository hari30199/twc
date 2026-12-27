//! Local operator command. No HTTP route is allowed to bootstrap or mint credentials.
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{env, fs::OpenOptions, io::Write, net::IpAddr, os::unix::fs::OpenOptionsExt};
use twc_application::{admin::new_staff_token, auth::hash_token};
use twc_infrastructure::admin::{provision, Provision};

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [action, subject, file] = args.as_slice() else {
        return Err(
            "usage: staff bootstrap NAME NEW_FILE | staff rotate STAFF_UUID NEW_FILE".into(),
        );
    };
    let command = match action.as_str() {
        "bootstrap" => Provision::Bootstrap(subject.clone()),
        "rotate" => Provision::Rotate(subject.parse().map_err(|_| "invalid staff UUID")?),
        _ => return Err("expected bootstrap or rotate".into()),
    };
    if env::var("TWC_ENV").as_deref() != Ok("development") {
        return Err("local development only".into());
    }
    let options = env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL required")?
        .parse::<PgConnectOptions>()
        .map_err(|_| "invalid DATABASE_URL")?;
    if !options
        .get_host()
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
    {
        return Err("use a numeric loopback database host".into());
    }
    let db = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|_| "database unavailable")?;
    let local:bool=sqlx::query_scalar("SELECT COALESCE(inet_server_addr() <<= '127.0.0.0/8'::inet OR inet_server_addr()='::1'::inet,false)")
        .fetch_one(&db).await.map_err(|_|"cannot verify local database")?;
    if !local {
        return Err("database must listen on loopback".into());
    }
    // Persist before committing so an unwritable file cannot lock the operator out.
    let token = new_staff_token();
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)
        .map_err(|_| "provide a new, writable private file path")?;
    writeln!(output, "{token}")
        .and_then(|_| output.sync_all())
        .map_err(|_| "cannot persist token")?;
    let id = provision(&db, command, &hash_token(&token))
        .await
        .map_err(|e| format!("provisioning failed ({e}), discard the unused file"))?;
    println!("Staff {id} provisioned. Token expires in eight hours.");
    Ok(())
}
