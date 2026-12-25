use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use folio_protocol::api::{
    AcceptInvite, AcceptedInvite, ApiError, ChangePassword, ConfirmPassword, CreatedInvite,
    CreatedLink, Device, InviteInfo, InviteSummary, LoginRequest, Me, Member, NewInvite, Person,
    Role, ServerInfo, SessionResponse, SetAdmin, SetRole, SignupRequest, Workspace, WorkspaceName,
    WorkspaceSummary,
};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;

use crate::{Error, Result};

#[cfg(not(target_family = "wasm"))]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const ATTACHMENT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct Client {
    http: Arc<RwLock<reqwest::Client>>,
    server: String,
    base: String,
    pinned: bool,
    token: Option<String>,
}

impl Client {
    pub fn new(server: &str) -> Result<Self> {
        let server = crate::normalize_server(server)?;
        let (base, pin) = crate::split_pin(&server);
        let http = http_client(pin)?;
        Ok(Self {
            http: Arc::new(RwLock::new(http)),
            base: base.to_owned(),
            pinned: pin.is_some(),
            server,
            token: None,
        })
    }

    pub fn with_token(&self, token: impl Into<String>) -> Self {
        Self {
            token: Some(token.into()),
            ..self.clone()
        }
    }

    pub fn forget_connections(&self) {
        if let Ok(fresh) = http_client(self.pin()) {
            *self.http.write().unwrap_or_else(PoisonError::into_inner) = fresh;
        }
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    pub fn pin(&self) -> Option<&str> {
        crate::split_pin(&self.server).1
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub async fn reach(address: &str) -> Result<(Self, ServerInfo)> {
        let client = Self::new(address)?;
        let first = match client.server_info().await {
            Ok(info) => return Ok((client, info)),
            Err(e) => e,
        };
        let guessed_http = !address.contains("://") && client.server().starts_with("http://");
        if !guessed_http || !matches!(first, Error::Network(_)) {
            return Err(first);
        }
        let secure = Self::new(&format!("https://{}", address.trim()))?;
        match secure.server_info().await {
            Ok(info) => Ok((secure, info)),
            Err(Error::Network(message)) if is_certificate_problem(&message) => {
                Err(Error::Network(message))
            }
            Err(_) => Err(first),
        }
    }

    pub async fn server_info(&self) -> Result<ServerInfo> {
        let info: ServerInfo = self.json(Method::GET, "/server", None::<&()>).await?;
        if info.protocol != folio_protocol::PROTOCOL_VERSION {
            return Err(Error::Incompatible(info.protocol));
        }
        Ok(info)
    }

    pub async fn login(
        &self,
        username: &str,
        password: &str,
        device: &str,
    ) -> Result<SessionResponse> {
        let body = LoginRequest {
            username: username.trim().to_owned(),
            password: password.to_owned(),
            device: Some(device.to_owned()),
        };
        self.json(Method::POST, "/login", Some(&body)).await
    }

    pub async fn signup(&self, account: &SignupRequest) -> Result<SessionResponse> {
        self.json(Method::POST, "/signup", Some(account)).await
    }

    pub async fn logout(&self) -> Result<()> {
        self.empty(Method::POST, "/logout", None::<&()>).await
    }

    pub async fn me(&self) -> Result<Me> {
        self.json(Method::GET, "/me", None::<&()>).await
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        self.json(Method::GET, "/me/devices", None::<&()>).await
    }

    pub async fn sign_out_device(&self, id: &str) -> Result<()> {
        self.empty(Method::DELETE, &format!("/me/devices/{id}"), None::<&()>)
            .await
    }

    pub async fn create_device_link(&self) -> Result<CreatedLink> {
        self.json(Method::POST, "/me/device-link", None::<&()>)
            .await
    }

    pub async fn change_password(&self, current: &str, password: &str) -> Result<()> {
        let body = ChangePassword {
            current: current.to_owned(),
            password: password.to_owned(),
        };
        self.empty(Method::POST, "/me/password", Some(&body)).await
    }

    pub async fn delete_account(&self, password: &str) -> Result<()> {
        let body = ConfirmPassword {
            password: password.to_owned(),
        };
        self.empty(Method::DELETE, "/me", Some(&body)).await
    }

    pub async fn people(&self) -> Result<Vec<Person>> {
        self.json(Method::GET, "/people", None::<&()>).await
    }

    pub async fn invite_person(&self) -> Result<CreatedInvite> {
        self.json(Method::POST, "/people/invites", None::<&()>)
            .await
    }

    pub async fn create_reset_link(&self, user: &str) -> Result<CreatedLink> {
        self.json(Method::POST, &format!("/people/{user}/reset"), None::<&()>)
            .await
    }

    pub async fn set_admin(&self, user: &str, admin: bool) -> Result<()> {
        self.empty(
            Method::PATCH,
            &format!("/people/{user}"),
            Some(&SetAdmin { admin }),
        )
        .await
    }

    pub async fn remove_person(&self, user: &str) -> Result<()> {
        self.empty(Method::DELETE, &format!("/people/{user}"), None::<&()>)
            .await
    }

    pub async fn create_workspace(&self, name: &str) -> Result<WorkspaceSummary> {
        let body = WorkspaceName {
            name: name.trim().to_owned(),
        };
        self.json(Method::POST, "/workspaces", Some(&body)).await
    }

    pub async fn workspace(&self, id: &str) -> Result<Workspace> {
        self.json(Method::GET, &format!("/workspaces/{id}"), None::<&()>)
            .await
    }

    pub async fn rename_workspace(&self, id: &str, name: &str) -> Result<()> {
        let body = WorkspaceName {
            name: name.trim().to_owned(),
        };
        self.empty(Method::PATCH, &format!("/workspaces/{id}"), Some(&body))
            .await
    }

    pub async fn members(&self, workspace: &str) -> Result<Vec<Member>> {
        self.json(
            Method::GET,
            &format!("/workspaces/{workspace}/members"),
            None::<&()>,
        )
        .await
    }

    pub async fn set_role(&self, workspace: &str, user: &str, role: Role) -> Result<()> {
        self.empty(
            Method::PATCH,
            &format!("/workspaces/{workspace}/members/{user}"),
            Some(&SetRole { role }),
        )
        .await
    }

    pub async fn remove_member(&self, workspace: &str, user: &str) -> Result<()> {
        self.empty(
            Method::DELETE,
            &format!("/workspaces/{workspace}/members/{user}"),
            None::<&()>,
        )
        .await
    }

    pub async fn create_invite(&self, workspace: &str, role: Role) -> Result<CreatedInvite> {
        let body = NewInvite {
            role,
            uses: None,
            days: None,
        };
        self.json(
            Method::POST,
            &format!("/workspaces/{workspace}/invites"),
            Some(&body),
        )
        .await
    }

    pub async fn invites(&self, workspace: &str) -> Result<Vec<InviteSummary>> {
        self.json(
            Method::GET,
            &format!("/workspaces/{workspace}/invites"),
            None::<&()>,
        )
        .await
    }

    pub async fn revoke_invite(&self, workspace: &str, invite: &str) -> Result<()> {
        self.empty(
            Method::DELETE,
            &format!("/workspaces/{workspace}/invites/{invite}"),
            None::<&()>,
        )
        .await
    }

    pub async fn invite_info(&self, code: &str) -> Result<InviteInfo> {
        self.json(Method::GET, &format!("/invites/{code}"), None::<&()>)
            .await
    }

    pub async fn accept_invite(&self, code: &str, accept: &AcceptInvite) -> Result<AcceptedInvite> {
        self.json(
            Method::POST,
            &format!("/invites/{code}/accept"),
            Some(accept),
        )
        .await
    }

    pub async fn has_attachment(&self, workspace: &str, hash: &str) -> Result<bool> {
        let res = self
            .request(
                Method::HEAD,
                &format!("/workspaces/{workspace}/attachments/{hash}"),
            )
            .send()
            .await
            .map_err(|e| self.network(e))?;
        match res.status() {
            s if s.is_success() => Ok(true),
            StatusCode::NOT_FOUND => Ok(false),
            status => Err(Error::Api {
                status: status.as_u16(),
                code: "unexpected".into(),
                message: format!("The server answered {status}."),
            }),
        }
    }

    pub async fn put_attachment(&self, workspace: &str, hash: &str, bytes: Vec<u8>) -> Result<()> {
        let res = self
            .request(
                Method::PUT,
                &format!("/workspaces/{workspace}/attachments/{hash}"),
            )
            .timeout(ATTACHMENT_TIMEOUT)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(bytes)
            .send()
            .await
            .map_err(|e| self.network(e))?;
        check(res).await.map(drop)
    }

    pub async fn get_attachment(&self, workspace: &str, hash: &str) -> Result<Option<Vec<u8>>> {
        let res = self
            .request(
                Method::GET,
                &format!("/workspaces/{workspace}/attachments/{hash}"),
            )
            .timeout(ATTACHMENT_TIMEOUT)
            .send()
            .await
            .map_err(|e| self.network(e))?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let res = check(res).await?;
        Ok(Some(
            res.bytes().await.map_err(|e| self.network(e))?.to_vec(),
        ))
    }

    fn network(&self, e: reqwest::Error) -> Error {
        network(e, self.pinned)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}{path}", self.base, folio_protocol::API_PREFIX);
        let http = self
            .http
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut req = http.request(method, url).timeout(REQUEST_TIMEOUT);
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        req
    }

    async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl serde::Serialize>,
    ) -> Result<T> {
        let mut req = self.request(method, path);
        if let Some(body) = body {
            req = req.json(body);
        }
        let res = check(req.send().await.map_err(|e| self.network(e))?).await?;
        res.json::<T>()
            .await
            .map_err(|e| Error::Network(format!("unexpected answer: {e}")))
    }

    async fn empty(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl serde::Serialize>,
    ) -> Result<()> {
        let mut req = self.request(method, path);
        if let Some(body) = body {
            req = req.json(body);
        }
        check(req.send().await.map_err(|e| self.network(e))?)
            .await
            .map(drop)
    }
}

async fn check(res: reqwest::Response) -> Result<reqwest::Response> {
    let status = res.status();
    if status.is_success() {
        return Ok(res);
    }
    let text = res.text().await.unwrap_or_default();
    Err(match serde_json::from_str::<ApiError>(&text) {
        Ok(e) => Error::Api {
            status: status.as_u16(),
            code: e.error,
            message: e.message,
        },
        Err(_) => Error::Api {
            status: status.as_u16(),
            code: "unexpected".into(),
            message: if status == StatusCode::NOT_FOUND {
                "There's no Folio server at this address.".into()
            } else {
                format!("The server answered {status}.")
            },
        },
    })
}

#[cfg(not(target_family = "wasm"))]
pub(crate) fn http_client(pin: Option<&str>) -> Result<reqwest::Client> {
    crate::install_crypto();
    let mut builder = reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(concat!("Folio/", env!("CARGO_PKG_VERSION")));
    if let Some(config) = crate::tls::config_for(pin) {
        builder = builder.tls_backend_preconfigured((*config).clone());
    }
    builder.build().map_err(|e| Error::Network(e.to_string()))
}

#[cfg(target_family = "wasm")]
fn http_client(_pin: Option<&str>) -> Result<reqwest::Client> {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        "folio-session",
        reqwest::header::HeaderValue::from_static("cookie"),
    );
    reqwest::Client::builder()
        .default_headers(headers)
        .build()
        .map_err(|e| Error::Network(e.to_string()))
}

#[cfg(not(target_family = "wasm"))]
fn is_certificate_problem(message: &str) -> bool {
    message == crate::tls::OWN_CERTIFICATE || message == crate::tls::PIN_MISMATCH
}

#[cfg(target_family = "wasm")]
fn is_certificate_problem(_message: &str) -> bool {
    false
}

#[cfg(target_family = "wasm")]
fn network(e: reqwest::Error, _pinned: bool) -> Error {
    Error::Network(if e.is_timeout() {
        "The server took too long to answer.".into()
    } else {
        "Couldn't reach the server. Check your connection.".into()
    })
}

#[cfg(not(target_family = "wasm"))]
fn network(e: reqwest::Error, pinned: bool) -> Error {
    if let Some(problem) = crate::tls::certificate_problem(&e, pinned) {
        Error::Network(problem.into())
    } else if e.is_timeout() {
        Error::Network("The server took too long to answer.".into())
    } else if e.is_connect() {
        Error::Network("Couldn't reach the server. Check the address and your connection.".into())
    } else {
        Error::Network(e.to_string())
    }
}
