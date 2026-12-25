# Self-hosting Folio

`folio-server` is one small program. It keeps everything in one data folder: a SQLite database, the
attached images and a `folio.toml` settings file. It runs comfortably on the smallest VPS you can rent
(1 vCPU, 1 GB RAM). Idle, it uses about 10 MB of memory.

There are two places to run it:

- **On your own network**, for an office or a household. Any always-on Linux or Windows computer
  will do. No domain name, no open ports on the internet, and it keeps working when the internet is
  down. One script sets it up in a few minutes: see [Local network](#local-network).
- **On a VPS**, so people can sync from anywhere. The rest of this guide takes a fresh Ubuntu 24.04
  or Debian 12 server to a running Folio server with HTTPS. Most of it is copy and paste. Allow about
  15 minutes, plus the time the server needs to build Folio if you take the Docker path.

On a VPS there are two ways to run it. Pick one:

- **A. Docker Compose** (recommended). Two containers: Folio, and Caddy for automatic HTTPS. Updating
  is one command.
- **B. systemd**. The static `folio-server` binary as a system service, with Caddy installed from its
  package. Nothing is compiled on the server, so this is the quickest way onto a 1 GB machine.

## Local network

On a network you control, the server talks to Folio directly over HTTPS with a certificate it makes
for itself. Nobody has to buy a domain or a certificate. Instead, the address the server gives you
ends in the certificate's fingerprint (`#pin=` and 64 characters), and Folio accepts that certificate
and no other. Someone else on the same Wi-Fi can't pose as the server or read what's sent.

**Linux** (any distribution with systemd, x86-64 or ARM64):

```sh
curl -fsSL https://github.com/SilverBoi78/folio/releases/latest/download/install-server.sh | sh
```

It asks for sudo, installs `/usr/local/bin/folio-server`, keeps its data in `/var/lib/folio`, runs it
as a `folio` system user with systemd, and opens port 8443 if ufw or firewalld is on.

**Windows** 10 or 11: open PowerShell with **Run as administrator**, then:

```powershell
irm https://github.com/SilverBoi78/folio/releases/latest/download/install-server.ps1 | iex
```

It installs to `C:\Program Files\Folio Server`, keeps its data in `C:\ProgramData\Folio Server`
(readable only by administrators), starts it at boot as a scheduled task running as SYSTEM, and lets
port 8443 through Windows Firewall on private networks.

Both scripts then ask for a username for your account, and print the address to use:

```
In Folio, choose Add a server and paste this address:
  https://192.168.1.54:8443#pin=45b8cc3aacd112cc8f91cee96941568c9a022a68098514236a77c2d71675fb6b
```

Paste the whole line into **Add a server** in Folio and sign in. To bring other people in, make a
shared workspace and use **Share**: the invite links it makes carry the fingerprint too, so the
people you send them to just paste them into Folio.

A few things worth knowing:

- **Give the server a fixed address.** In your router's settings, reserve its current IP address for
  it (often called a *DHCP reservation*). If its address changes, people's Folio can't find it.
- **On Windows, the network must be Private.** Windows blocks incoming connections on networks marked
  *Public*. Change it in **Settings › Network & internet › (your network) › Network profile type**.
- **Keep the `tls` folder.** The certificate lives in the data folder's `tls` folder, and backups
  include it. If it's deleted, the server makes a new one with a new fingerprint, and everyone has to
  add the server again with the new address.
- **Admin commands** run as the server's account. On Linux:
  `sudo -u folio FOLIO_DATA=/var/lib/folio folio-server invite`. On Windows, as administrator:
  `& 'C:\Program Files\Folio Server\folio-server.exe' --data 'C:\ProgramData\Folio Server' invite`.
  `folio-server address` prints the address again.
- **Updating:** run the same script again. It replaces the program and keeps the data and settings.

To do it by hand instead, download the binary from the releases page and run:

```sh
folio-server init --lan        # listen on 0.0.0.0:8443 with the server's own certificate
folio-server user add yourname
folio-server serve
```

### On a VPS without a domain

The same setup works on a VPS that only has an IP address: Folio trusts the server's own certificate by
its fingerprint, over the internet as well. Run the install script there, open port 8443 in the
provider's firewall, and check the address it prints. If it shows a private address, put the public one in
`folio.toml` and restart the server:

```toml
public_url = "https://203.0.113.9:8443"
```

`folio-server address` then prints the address to use, with the fingerprint. Browsers can't check a
fingerprint, so invite pages show a certificate warning there. Pasting the link into Folio always works.

The rest of this guide is about running Folio on a VPS with a domain. [Make your account](#3-make-your-account),
[Invite people](#4-invite-people), [Settings](#settings) and [Backups](#backups) apply to both.

## On a VPS: what you need

- A VPS with a public IP address, running Ubuntu 24.04 or Debian 12, and SSH access as a user that
  can `sudo`.
- A domain name, or a subdomain such as `notes.example.com`. Its DNS needs an **A record** (and an
  **AAAA record** if the server has IPv6) pointing at the server. Set this first: Caddy can only get
  a certificate once the name resolves.
- Ports 80 and 443 reachable from the internet. Caddy uses port 80 to prove to Let's Encrypt that it
  owns the domain.

Everywhere below, replace `notes.example.com` with your own domain.

## 1. Prepare the server

Log in, update it and turn on the firewall:

```sh
sudo apt update && sudo apt -y upgrade
sudo apt -y install ufw
sudo ufw allow OpenSSH
sudo ufw allow 80/tcp
sudo ufw allow 443
sudo ufw --force enable
```

Check that your domain points here. This should print the server's IP address:

```sh
getent hosts notes.example.com
```

## 2A. Run it with Docker Compose

Install Docker:

```sh
curl -fsSL https://get.docker.com | sudo sh
```

On a 1 GB server, add 2 GB of swap first. Building Folio needs more memory than running it, and the
build fails without swap:

```sh
sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile
sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
```

Get the Folio source and tell it your domain:

```sh
sudo apt -y install git
git clone <your Folio repository URL> folio
cd folio/deploy
echo "FOLIO_DOMAIN=notes.example.com" > .env
```

Build and start. The first build takes about 10 minutes on 1 vCPU; later builds reuse most of the work:

```sh
sudo docker compose up -d --build
```

To skip the build, use the published image instead: in `docker-compose.yml`, replace the `build:`
lines of the `folio` service with `image: ghcr.io/<owner>/folio-server:latest` (the owner is the
GitHub account the releases come from), then run `sudo docker compose up -d`. The image is built for
x86-64 and ARM64, and swap isn't needed.

Check that it answers over HTTPS. The certificate can take a few seconds the first time:

```sh
curl https://notes.example.com/api/v1/server
```

You should see `{"name":"folio","version":"…","protocol":1,"open_signup":false}`.

Admin commands run inside the container:

```sh
alias folio-server='sudo docker compose -f ~/folio/deploy/docker-compose.yml exec folio folio-server'
```

Continue with [step 3](#3-make-your-account).

### If the server already runs a web server in Docker

Ports 80 and 443 can only belong to one program, so let the web server that's there pass Folio's address on.
`deploy/docker-compose.proxy.yml` starts only Folio, which keeps it out of the other project's network. Save
it as `docker-compose.yml` in a folder of its own, with this `.env` next to it, and run
`sudo docker compose up -d`:

```sh
FOLIO_DOMAIN=notes.example.com
FOLIO_BIND=172.17.0.1
```

`172.17.0.1` is Docker's own address for the server. Containers can reach it and the internet can't. For a web
server that doesn't run in Docker, leave `FOLIO_BIND` out and use `127.0.0.1:8080` below. If the web server is
Caddy, add this to its `Caddyfile` and reload it:

```
notes.example.com {
	encode zstd gzip
	reverse_proxy 172.17.0.1:8080
}
```

A VPS without a domain can use a name such as `folio.203-0-113-9.sslip.io`, which points at the IP address in it.
Then browsers trust the server and nobody needs a fingerprint.

## 2B. Run it with systemd

On your own computer, build the static binary. It runs on any x86-64 Linux:

```sh
rustup target add x86_64-unknown-linux-musl
sudo apt install musl-tools          # on Arch: sudo pacman -S musl
cargo build --release -p folio-server --target x86_64-unknown-linux-musl
scp target/x86_64-unknown-linux-musl/release/folio-server deploy/folio-server.service deploy/backup.sh you@notes.example.com:
```

Or skip the build and the next two steps: on the server,
`curl -fsSL https://github.com/SilverBoi78/folio/releases/latest/download/install-server.sh | sh -s -- --public-url https://notes.example.com`
downloads the release binary, checks it, creates the `folio` user and data folder, and starts the
service listening on `127.0.0.1:8080`. Then continue with Caddy below.

Every release also has the static binaries on their own, `folio-server-linux-x86_64` and
`folio-server-linux-aarch64` (for ARM servers), each with a `.sha256` file to check it against
(`sha256sum -c folio-server-linux-x86_64.sha256`). The CI workflow also builds the x86-64
binary when it's run with `what=servers` (the `folio-server-linux-x86_64` artifact).

On the server, install it and create the account it runs as:

```sh
sudo install -m 755 folio-server /usr/local/bin/folio-server
sudo install -m 755 backup.sh /usr/local/bin/folio-backup
sudo install -m 644 folio-server.service /etc/systemd/system/folio-server.service
sudo useradd --system --home-dir /var/lib/folio --shell /usr/sbin/nologin folio
sudo install -d -o folio -g folio -m 700 /var/lib/folio
```

Every admin command has to run as that `folio` account. If root runs one, the files it creates
aren't readable by the server. This alias does it for you:

```sh
alias folio-server='sudo -u folio FOLIO_DATA=/var/lib/folio /usr/local/bin/folio-server'
```

Create the settings file and start the service:

```sh
folio-server init --public-url https://notes.example.com
sudo systemctl enable --now folio-server
```

Install Caddy from its official package:

```sh
sudo apt -y install debian-keyring debian-archive-keyring apt-transport-https curl
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | sudo tee /etc/apt/sources.list.d/caddy-stable.list
sudo apt update && sudo apt -y install caddy
```

Point it at Folio. Replace the whole of `/etc/caddy/Caddyfile` with:

```
notes.example.com {
	encode zstd gzip
	reverse_proxy 127.0.0.1:8080
}
```

```sh
sudo systemctl reload caddy
curl https://notes.example.com/api/v1/server
```

## 3. Make your account

```sh
folio-server user add yourname --name "Your Name"
```

It asks for a password twice (at least 8 characters). Then open Folio on your computer, click the
workspace name at the top of the sidebar, choose **Add a server**, enter `notes.example.com`, and
sign in. Your workspaces on the server appear in the same menu, under the server's address; **New
shared workspace** makes one. Folio keeps your sign-in in the system keychain (Secret Service on
Linux, Credential Manager on Windows), so you only sign in once per computer.

## 4. Invite people

From the app, a workspace's owner clicks **Share** at the top of the window, picks *Can edit* or *Can
view*, and copies the link. The person you send it to opens it and clicks **Open in Folio** (or pastes it
into **Use a link** in Folio's workspace menu) and makes an account or signs in. You can also
make a link from the server:

```sh
folio-server invite --workspace "Family" --role editor
folio-server invite                 # an account only, without a workspace
```

The link opens a short page that explains what to do with it. Links work once and last 7 days, unless
you pass `--uses` and `--days`.

**Roles:** *Owners* can do everything, including inviting people, changing roles and removing members.
*Editors* can change pages. *Viewers* can read them and see who else is there, but the server refuses
their edits. A workspace always keeps at least one owner.

The first account you add can also look after people from the app, in **Settings › Servers and accounts ›
Manage…**: invite someone, make a new-password link, remove people, and let others manage the server too.

The same from the server:

```sh
folio-server user list
folio-server user admin yourname    # may manage people from the app; --remove takes it away
folio-server user passwd yourname   # new password, and every device is signed out
```

## Settings

`folio-server init` writes `folio.toml` in the data folder. Each setting can also come from an
environment variable, which wins over the file (Docker Compose sets two that way).

| Setting | Variable | Default | What it does |
|---|---|---|---|
| `listen` | `FOLIO_LISTEN` | `127.0.0.1:8080` | Address and port to listen on. Keep it on `127.0.0.1` behind Caddy. |
| `public_url` | `FOLIO_PUBLIC_URL` | none | The `https://` address people use. Invite links are built from it. |
| `open_signup` | `FOLIO_OPEN_SIGNUP` | `false` | Let anyone who can reach the server make an account. |
| `attachment_quota_mb` | `FOLIO_ATTACHMENT_QUOTA_MB` | `1024` | Image storage each workspace may use. |
| `session_days` | `FOLIO_SESSION_DAYS` | `90` | A device stays signed in this long after it was last used. |
| `web` | `FOLIO_WEB` | `true` | Serve the web app at the server's address. |
| `self_signed_tls` | `FOLIO_SELF_SIGNED_TLS` | `false` | Serve HTTPS directly, with a certificate the server makes in `tls/`. For a local network, without Caddy. Links include its fingerprint. |

The data folder comes from `--data` or `FOLIO_DATA`. Restart the server after changing a setting
(`sudo systemctl restart folio-server`, or `sudo docker compose restart folio`).

## Reach your notes from anywhere

Open the server's address in any browser and sign in. There's nothing else to install: the web app is
part of the server. On a phone, the browser's **Add to Home Screen** makes it open like an app.

Browsers need a certificate they trust, so the web app needs one of these:

- **A domain**, as in the VPS guide above. Caddy gets the certificate.
- **A home server through [Tailscale](https://tailscale.com)**, without a domain or open ports. Install it
  on the server and on your devices, turn on *HTTPS certificates* in its admin page, and run
  `sudo tailscale serve --bg 8080` with `listen = "127.0.0.1:8080"`. Put the `https://….ts.net` address it
  prints in `public_url`.

With the server's own certificate (`self_signed_tls`) browsers show a warning, and the web app can't keep
notes for working offline. The Folio app for computers has no such limit.

People who guess passwords are slowed down after 10 tries for a username, or 50 from one address. Behind a
proxy, the address comes from the last entry of `X-Forwarded-For`, which Caddy sets.

## Backups

`folio-server backup` writes one `.tar.gz` holding a consistent copy of the database (taken while the
server keeps running), `folio.toml` and every attachment. `deploy/backup.sh` runs it and keeps the 14
newest archives in `/var/backups/folio`.

With systemd:

```sh
sudo /usr/local/bin/folio-backup
echo '15 3 * * * root /usr/local/bin/folio-backup >/dev/null' | sudo tee /etc/cron.d/folio-backup
```

With Docker Compose:

```sh
sudo FOLIO_COMPOSE_DIR=$HOME/folio/deploy ~/folio/deploy/backup.sh
echo "15 3 * * * root FOLIO_COMPOSE_DIR=$HOME/folio/deploy $HOME/folio/deploy/backup.sh >/dev/null" | sudo tee /etc/cron.d/folio-backup
```

A backup that only lives on the same server isn't much of a backup. Copy `/var/backups/folio`
somewhere else from time to time, for example with `rsync` from your own computer.

**Restoring:** stop the server, empty the data folder, unpack the archive into it, and start again.

```sh
sudo systemctl stop folio-server
sudo -u folio sh -c 'rm -rf /var/lib/folio/* && tar -xzf /var/backups/folio/folio-backup-….tar.gz -C /var/lib/folio'
sudo systemctl start folio-server
```

With Docker, use `sudo docker compose stop folio`, then
`sudo docker compose run --rm --entrypoint sh -v /var/backups/folio:/backups folio -c 'rm -rf /data/* && tar -xzf /backups/folio-backup-….tar.gz -C /data'`,
then `sudo docker compose up -d`.

## Updating

Docker Compose: `cd ~/folio && git pull && cd deploy && sudo docker compose up -d --build`. With the
published image, `sudo docker compose pull && sudo docker compose up -d`.

systemd: copy the new binary over the old one, then `sudo systemctl restart folio-server`. If you used
the install script, running it again does this.

The desktop app and the server check each other's protocol version. When a release changes it, the
release notes say so; update the server and the apps together.

Database changes are applied automatically when the new version starts. Take a backup first.

## Troubleshooting

- **`curl` can't connect, or there's a certificate error.** Caddy hasn't got a certificate yet. Check
  that the domain resolves to this server and that ports 80 and 443 are open, then read Caddy's log
  (`sudo docker compose logs caddy` or `sudo journalctl -u caddy`).
- **`502 Bad Gateway`.** Caddy is fine but Folio isn't running. Read its log:
  `sudo docker compose logs folio` or `sudo journalctl -u folio-server`.
- **`attempt to write a readonly database` or `permission denied`.** An admin command ran as the wrong
  user. With systemd, fix the owner: `sudo chown -R folio:folio /var/lib/folio`.
- **The Docker build stops with `signal: 9, SIGKILL`.** The server ran out of memory. Add the swap
  file from step 2A.
- **Folio says it can't reach a server on the local network.** Check that the server's computer
  still has the address in the link (`folio-server address` prints it), that the firewall allows port
  8443, and on Windows that the network is set to Private.
- **Folio says the certificate doesn't match the fingerprint.** The server's `tls` folder was deleted
  or replaced, so it has a new certificate. Everyone adds the server again with the new address. If
  nobody touched the folder, something else is answering at that address: don't sign in.
- **More detail in the log.** Set `RUST_LOG=folio_server=debug` in the service's environment.
