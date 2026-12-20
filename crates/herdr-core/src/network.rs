//! Offline stub: Cloud and P2P relay networking are compiled out in Herdi Core.
//! Only local and direct SSH machines are supported.

use crate::machines::{Dialed, Machine};
use crate::rpc::RpcError;
use crate::runtime::Core;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::sync::Arc;

pub(crate) const TARGET: &str = "net:";

pub mod chain {
    pub fn hex_encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}

fn disabled_err() -> RpcError {
    RpcError::new(
        "disabled",
        "cloud and P2P relay networking are compiled out in Herdi Core",
        "use SSH machines instead: herdi-core machine add <ssh-target>",
    )
}

#[derive(Default)]
pub(crate) struct Enrollment;

#[derive(Default)]
pub(crate) struct LoginFlow;

impl LoginFlow {
    pub fn cancel(&self) -> NetworkLoginCancelResult {
        NetworkLoginCancelResult { cancelled: false }
    }

    pub async fn start(
        &self,
        _core: &crate::api::Call<'_>,
        _params: NetworkLoginStartParams,
    ) -> Result<NetworkLoginStartResult, RpcError> {
        Err(disabled_err())
    }

    pub async fn wait(&self, _core: &crate::api::Call<'_>) -> Result<NetworkLoginWaitResult, RpcError> {
        Err(disabled_err())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Peer {
    pub session: Option<String>,
}

impl Peer {
    pub fn trusted(&self) -> bool {
        false
    }
    pub fn restricted(&self) -> bool {
        true
    }
    pub fn grant_key(&self) -> String {
        String::new()
    }
    pub fn closed(&self) -> std::future::Pending<()> {
        std::future::pending()
    }
    pub fn finish(&self) {}
    pub fn is_ended(&self) -> bool {
        true
    }
    pub fn remote_id(&self) -> String {
        String::new()
    }
    pub fn is_live_admin(&self) -> bool {
        false
    }
    pub fn same_network(&self, _net: &Network) -> bool {
        false
    }
    pub fn while_trusted<R>(&self, _f: impl FnOnce() -> R) -> Option<R> {
        None
    }
}

pub(crate) struct Network;

impl Network {
    pub(crate) fn id(&self) -> [u8; 32] {
        [0; 32]
    }
    pub(crate) fn has_core(&self, _id: &str) -> bool {
        false
    }
    pub(crate) fn shadowed_name(&self, _core_id: &str) -> Option<String> {
        None
    }
    pub(crate) fn sync_machines(&self, _core: &Arc<Core>) {}
    pub(crate) fn merge_machine_views(&self, _machines: &mut Vec<crate::remote::MachineView>) {}
    pub(crate) async fn dial(
        self: &Arc<Self>,
        _core: &Arc<Core>,
        _m: &Machine,
        _hello: Value,
        _allow_fallback: bool,
    ) -> Result<Dialed, RpcError> {
        Err(disabled_err())
    }
    pub(crate) async fn create_invite_rpc(
        &self,
        _p: NetworkInviteCreateParams,
        _requester: Option<String>,
    ) -> Result<NetworkInviteResult, RpcError> {
        Err(disabled_err())
    }
    pub(crate) fn list_invites(&self, _requester: Option<String>) -> Vec<PendingInviteSummary> {
        Vec::new()
    }
    pub(crate) fn cancel_invite_rpc(&self, _id: Option<&str>, _requester: Option<String>) -> NetworkInviteCancelResult {
        NetworkInviteCancelResult { cancelled: 0, note: None }
    }
    pub(crate) async fn set_relays_rpc(
        &self,
        _core: &Arc<Core>,
        _relays: Vec<RelayEndpointView>,
        _claim_token: Option<String>,
    ) -> Result<NetworkRelaysResult, RpcError> {
        Err(disabled_err())
    }
    pub(crate) async fn set_access_rpc(
        &self,
        _core: &Arc<Core>,
        _p: crate::api::MachineAccessParams,
    ) -> Result<NetworkAccessResult, RpcError> {
        Err(disabled_err())
    }
    pub(crate) fn block(
        &self,
        _core: &Arc<Core>,
        _machine: &str,
        _off: bool,
    ) -> Result<NetworkBlockResult, RpcError> {
        Err(disabled_err())
    }
    pub(crate) fn match_member(&self, _machine: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    pub(crate) async fn revoke_member_rpc(
        &self,
        _core: &Arc<Core>,
        _target: &str,
    ) -> Result<NetworkRevokeResult, RpcError> {
        Err(disabled_err())
    }
    pub(crate) fn peer_link_token(&self, _target: &str) -> (Option<String>, u64) {
        (None, 0)
    }
    pub(crate) async fn wait_for_peer_link(&self, _target: &str, _wake_token: (Option<String>, u64)) {
        std::future::pending::<()>().await;
    }
}

pub(crate) fn reload(_core: &Arc<Core>) -> io::Result<()> {
    Ok(())
}

pub(crate) fn status(_core: &Arc<Core>) -> Result<NetworkStatusResult, RpcError> {
    Ok(NetworkStatusResult::default())
}

pub(crate) async fn leave(_core: &Arc<Core>) -> Result<NetworkLeaveResult, RpcError> {
    Err(disabled_err())
}

pub(crate) fn peer_key(_target: &str) -> Option<String> {
    None
}

pub(crate) fn is_target(_target: &str) -> bool {
    false
}

pub(crate) async fn peer_closed(peer: Option<&Peer>) {
    match peer {
        Some(peer) => peer.closed().await,
        None => std::future::pending().await,
    }
}

pub(crate) fn colliding_ssh_machine(_core: &Core, _id: &str) -> Option<String> {
    None
}

pub(crate) fn identity_available(core: &Core, identity: &crate::api::CoreInfo) -> bool {
    let st = core.lock();
    identity.id != core.info.id
        && !st.machines.iter().any(|m| m.id == identity.id)
        && !crate::remote::ssh_peer_claims(&st, &identity.id)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RelayEndpointView {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qad_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PendingInviteSummary {
    pub id: String,
    pub admin: bool,
    pub inbound: String,
    pub outbound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl: Option<String>,
    pub hidden: bool,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct NetworkLoginStartParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkLoginStartResult {
    pub user_code: String,
    pub url: String,
    pub fingerprint: String,
    pub expires_in: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkLoginWaitResult {
    pub joined: bool,
    pub network_id: String,
    pub own_key: String,
    pub relays: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkLoginCancelResult {
    pub cancelled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkBlockedMember {
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkShadowedMember {
    pub member: String,
    pub machine: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkMemberView {
    pub key: String,
    pub fingerprint: String,
    pub name: String,
    pub admin: bool,
    pub is_self: bool,
    pub blocked: bool,
    pub inbound: String,
    pub outbound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct NetworkStatusResult {
    pub joined: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relays: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default)]
    pub admin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket_exp: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_state: Option<String>,
    #[serde(default)]
    pub equivocated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<NetworkMemberView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<NetworkBlockedMember>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shadowed: Vec<NetworkShadowedMember>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkLeaveResult {
    pub left: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkBlockResult {
    pub key: String,
    pub blocked: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct NetworkInviteCreateParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbound: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkInviteResult {
    pub id: String,
    pub token: String,
    pub admin: bool,
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os_warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr_svg: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkInviteCancelResult {
    pub cancelled: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkRevokeResult {
    pub key: String,
    pub name: String,
    pub rev: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkAccessResult {
    pub key: String,
    pub name: String,
    pub admin: bool,
    pub inbound: String,
    pub outbound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    pub rev: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct NetworkRelaysResult {
    pub relays: Vec<RelayEndpointView>,
    pub rev: u64,
}
