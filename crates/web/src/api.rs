use folio_protocol::api::{AcceptInvite, Role, SignupRequest};
use folio_sync::Client;
use serde::Deserialize;
use wasm_bindgen::JsValue;

use crate::{Answer, args, fail, json};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Body {
    username: String,
    name: Option<String>,
    password: String,
    current: String,
    device: String,
    code: String,
    account: Option<SignupRequest>,
    new_password: Option<String>,
    workspace_id: String,
    user_id: String,
    device_id: String,
    role: Option<Role>,
    admin: bool,
}

pub async fn request(origin: &str, method: &str, body: &str) -> Answer {
    let client = Client::new(origin).map_err(fail)?;
    let b: Body = args(body)?;
    let workspace = b.workspace_id.as_str();
    let done = |result: folio_sync::Result<()>| result.map(|()| JsValue::NULL).map_err(fail);
    let role = || b.role.ok_or_else(|| fail("missing role"));
    match method {
        "server" => json(&client.server_info().await.map_err(fail)?),
        "me" => match client.me().await {
            Ok(me) => json(&me),
            Err(e) if e.is_unauthorized() => Ok(JsValue::NULL),
            Err(e) => Err(fail(e)),
        },
        "login" => json(
            &client
                .login(&b.username, &b.password, &b.device)
                .await
                .map_err(fail)?,
        ),
        "signup" => json(
            &client
                .signup(&SignupRequest {
                    username: b.username.trim().to_owned(),
                    name: b.name.filter(|n| !n.trim().is_empty()),
                    password: b.password,
                    device: Some(b.device),
                })
                .await
                .map_err(fail)?,
        ),
        "logout" => done(client.logout().await),
        "inviteInfo" => json(&client.invite_info(&b.code).await.map_err(fail)?),
        "acceptInvite" => json(
            &client
                .accept_invite(
                    &b.code,
                    &AcceptInvite {
                        account: b.account,
                        password: b.new_password,
                        device: Some(b.device),
                    },
                )
                .await
                .map_err(fail)?,
        ),
        "createWorkspace" => json(
            &client
                .create_workspace(b.name.as_deref().unwrap_or_default())
                .await
                .map_err(fail)?,
        ),
        "renameWorkspace" => done(
            client
                .rename_workspace(workspace, b.name.as_deref().unwrap_or_default())
                .await,
        ),
        "members" => json(&client.members(workspace).await.map_err(fail)?),
        "setMemberRole" => done(client.set_role(workspace, &b.user_id, role()?).await),
        "removeMember" => done(client.remove_member(workspace, &b.user_id).await),
        "createInvite" => json(
            &client
                .create_invite(workspace, role()?)
                .await
                .map_err(fail)?,
        ),
        "devices" => json(&client.devices().await.map_err(fail)?),
        "signOutDevice" => done(client.sign_out_device(&b.device_id).await),
        "createDeviceLink" => json(&client.create_device_link().await.map_err(fail)?),
        "changePassword" => done(client.change_password(&b.current, &b.password).await),
        "deleteAccount" => done(client.delete_account(&b.password).await),
        "people" => json(&client.people().await.map_err(fail)?),
        "invitePerson" => json(&client.invite_person().await.map_err(fail)?),
        "createResetLink" => json(&client.create_reset_link(&b.user_id).await.map_err(fail)?),
        "setAdmin" => done(client.set_admin(&b.user_id, b.admin).await),
        "removePerson" => done(client.remove_person(&b.user_id).await),
        other => Err(fail(format!("unknown request {other}"))),
    }
}
