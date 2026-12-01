//! Web Push transport and a durable PostgreSQL outbox. No external broker.
//! Payloads deliberately contain no request text, names, or personnel data.
use crate::{
    auth::{hash, WorkspacePrincipal},
    error::{ApiError, Result},
    AppState,
};
use axum::{extract::State, Json};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sea_orm::{ConnectionTrait,DbBackend,Statement,TransactionTrait};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;
use web_push::{ContentEncoding, SubscriptionInfo, VapidSignatureBuilder, WebPushMessageBuilder};

pub struct PushService {
    public_key: String,
    private_key: String,
    subject: std::sync::RwLock<Option<String>>,
    client: reqwest::Client,
}
impl PushService {
    pub fn from_env() -> std::result::Result<Option<Arc<Self>>, String> {
        if std::env::var("WEB_PUSH_ENABLED").as_deref() != Ok("true") {
            return Ok(None);
        }
        let public_key =
            std::env::var("VAPID_PUBLIC_KEY").map_err(|_| "VAPID_PUBLIC_KEY is required")?;
        let private_key =
            std::env::var("VAPID_PRIVATE_KEY").map_err(|_| "VAPID_PRIVATE_KEY is required")?;
        let subject = std::env::var("VAPID_SUBJECT").ok().filter(|value|!value.trim().is_empty());
        Ok(Some(Self::configured_optional(public_key, private_key, subject)?))
    }
    pub fn configured(
        public_key: String,
        private_key: String,
        subject: String,
    ) -> std::result::Result<Arc<Self>, String> {
        Self::configured_optional(public_key,private_key,Some(subject))
    }
    pub fn configured_without_contact(public_key:String,private_key:String)->std::result::Result<Arc<Self>,String>{
        Self::configured_optional(public_key,private_key,None)
    }
    fn configured_optional(public_key:String,private_key:String,subject:Option<String>)->std::result::Result<Arc<Self>,String>{
        if let Some(value)=subject.as_deref(){validate_subject(value)?;}
        let public = URL_SAFE_NO_PAD
            .decode(&public_key)
            .map_err(|_| "Invalid VAPID public key")?;
        let private = URL_SAFE_NO_PAD
            .decode(&private_key)
            .map_err(|_| "Invalid VAPID private key")?;
        if public.len() != 65 || public[0] != 4 || private.len() != 32 {
            return Err(
                "VAPID requires a P-256 key pair (65-byte public / 32-byte private)".into(),
            );
        }
        let parsed = VapidSignatureBuilder::from_base64_no_sub(&private_key)
            .map_err(|_| "Invalid VAPID signing key")?;
        if parsed.get_public_key().as_slice() != public.as_slice() {
            return Err("VAPID public and private keys do not match".into());
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .build()
            .map_err(|_| "Unable to initialize push transport")?;
        Ok(Arc::new(Self {
            public_key,
            private_key,
            subject:std::sync::RwLock::new(subject),
            client,
        }))
    }
    async fn send(&self, info: &SubscriptionInfo, payload: &[u8]) -> std::result::Result<u16, ()> {
        validate_endpoint(&info.endpoint).map_err(|_| ())?;
        let mut signature =
            VapidSignatureBuilder::from_base64(&self.private_key, info).map_err(|_| ())?;
        let subject=self.subject.read().map_err(|_| ())?.clone().ok_or(())?;
        signature.add_claim("sub", subject.as_str());
        let mut builder = WebPushMessageBuilder::new(info);
        builder.set_vapid_signature(signature.build().map_err(|_| ())?);
        builder.set_payload(ContentEncoding::Aes128Gcm, payload);
        builder.set_ttl(3600);
        let message = builder.build().map_err(|_| ())?;
        let encrypted = message.payload.ok_or(())?;
        let mut request = self
            .client
            .post(&info.endpoint)
            .header("ttl", message.ttl.to_string())
            .header("urgency", "high")
            .header("content-type", "application/octet-stream")
            .header("content-encoding", "aes128gcm");
        for (key, value) in encrypted.crypto_headers {
            request = request.header(key, value);
        }
        Ok(request
            .body(encrypted.content)
            .send()
            .await
            .map_err(|_| ())?
            .status()
            .as_u16())
    }
    pub fn ready(&self)->bool {self.subject.read().map(|subject|subject.is_some()).unwrap_or(false)}
    fn subject(&self)->Option<String>{self.subject.read().ok().and_then(|subject|subject.clone())}
    fn set_subject(&self,subject:Option<String>)->std::result::Result<(),String>{
        if let Some(value)=subject.as_deref(){validate_subject(value)?;}
        *self.subject.write().map_err(|_|"Unable to update notification configuration")?=subject;Ok(())
    }
}

fn validate_subject(subject:&str)->std::result::Result<(),String>{
    let email=subject.strip_prefix("mailto:").is_some_and(|value|value.len()<=254 && !value.contains(char::is_whitespace) && value.split_once('@').is_some_and(|(local,domain)|!local.is_empty() && !domain.is_empty() && !domain.contains('@')));
    let url=reqwest::Url::parse(subject).ok().is_some_and(|url|url.scheme()=="https" && url.host_str().is_some() && url.username().is_empty() && url.password().is_none());
    if subject.len()>500 || !(email || url){return Err("Use a contact email (mailto:) or an HTTPS contact URL".into());}Ok(())
}

pub fn validate_endpoint(endpoint: &str) -> Result<()> {
    let url = reqwest::Url::parse(endpoint).map_err(|_| ApiError::bad("Invalid push endpoint"))?;
    let host = url.host_str().unwrap_or("");
    let allowed = [
        "fcm.googleapis.com",
        "updates.push.services.mozilla.com",
        "web.push.apple.com",
    ]
    .contains(&host)
        || host.ends_with(".notify.windows.com");
    if endpoint.len() > 4096
        || !allowed
        || url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
        || url.fragment().is_some()
    {
        return Err(ApiError::bad("Unsupported browser push service. Use a supported browser or contact your administrator."));
    }
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    pub p256dh: String,
    pub auth: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: Keys,
}
pub fn validate_subscription(b: &Subscription) -> Result<()> {
    validate_endpoint(&b.endpoint)?;
    let public = URL_SAFE_NO_PAD
        .decode(&b.keys.p256dh)
        .map_err(|_| ApiError::bad("Invalid device encryption key"))?;
    let auth = URL_SAFE_NO_PAD
        .decode(&b.keys.auth)
        .map_err(|_| ApiError::bad("Invalid device authentication key"))?;
    if public.len() != 65 || public[0] != 4 || auth.len() != 16 {
        return Err(ApiError::bad("Invalid device encryption keys"));
    }
    Ok(())
}
pub async fn config(State(s): State<AppState>, _: WorkspacePrincipal) -> Json<Value> {
    Json(
        json!({"enabled":s.push_enabled(),"public_key":s.push.as_ref().filter(|p|p.ready()).map(|p|p.public_key.as_str())}),
    )
}
async fn require_system_admin(state:&AppState,actor:&WorkspacePrincipal)->Result<()> {
    let row=state.db.query_one(Statement::from_sql_and_values(DbBackend::Postgres,"SELECT EXISTS(SELECT 1 FROM system_administrators WHERE user_id=$1)",vec![actor.id.into()])).await?.ok_or_else(ApiError::forbidden)?;
    if !row.try_get_by_index::<bool>(0)? {return Err(ApiError::forbidden());} Ok(())
}
/// Read the non-secret global contact. Only system administrators may manage it.
pub async fn admin_config(State(state):State<AppState>,actor:WorkspacePrincipal)->Result<Json<Value>>{
    require_system_admin(&state,&actor).await?;
    let saved=state.db.query_one(Statement::from_string(DbBackend::Postgres,"SELECT subject FROM push_operator_settings WHERE singleton".to_owned())).await?;
    let subject:Option<String>=match saved {Some(row)=>Some(row.try_get_by_index(0)?),None=>state.push.as_ref().and_then(|service|service.subject())};
    Ok(Json(json!({"subject":subject,"key_configured":state.push.is_some(),"enabled":state.push_enabled()})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorContact {subject:String}
pub async fn set_admin_config(State(state):State<AppState>,actor:WorkspacePrincipal,Json(body):Json<OperatorContact>)->Result<Json<Value>>{
    require_system_admin(&state,&actor).await?;
    let subject=body.subject.trim().to_owned();validate_subject(&subject).map_err(ApiError::bad)?;
    let tx=state.db.begin().await?;
    tx.execute(Statement::from_sql_and_values(DbBackend::Postgres,"INSERT INTO push_operator_settings(singleton,subject,updated_by) VALUES(true,$1,$2) ON CONFLICT(singleton) DO UPDATE SET subject=EXCLUDED.subject,updated_by=EXCLUDED.updated_by,updated_at=now()",vec![subject.clone().into(),actor.id.into()])).await?;
    super::audit_workspace(&tx,&actor,"push.contact_updated","push_settings",actor.id,json!({"updated":true})).await?;tx.commit().await?;
    if let Some(service)=state.push.as_ref(){service.set_subject(Some(subject)).map_err(ApiError::bad)?;}
    Ok(Json(json!({"ok":true,"enabled":state.push_enabled()})))
}
/// Load the administrator's contact before starting the delivery worker.
pub async fn load_operator_contact(state:&AppState)->Result<()> {
    if let Some(service)=state.push.as_ref(){
        if let Some(row)=state.db.query_one(Statement::from_string(DbBackend::Postgres,"SELECT subject FROM push_operator_settings WHERE singleton".to_owned())).await?{
            service.set_subject(Some(row.try_get_by_index(0)?)).map_err(ApiError::bad)?;
        }
    } Ok(())
}
pub async fn subscribe(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Subscription>,
) -> Result<Json<Value>> {
    if !s.push_enabled() {
        return Err(ApiError(axum::http::StatusCode::SERVICE_UNAVAILABLE,"Phone alerts have not been configured on this server. Requests still appear in your inbox.".into()));
    }
    validate_subscription(&b)?;
    let tx = s.db.begin().await?;
    // A device cannot be silently reassigned from a different identity.
    let id: Option<Uuid> = crate::repositories::push::subscribe_insert_push_subscriptions(
        &tx,
        (p.id).to_owned(),
        (hash(&b.endpoint)).to_owned(),
        (&b.endpoint).to_owned(),
        (&b.keys.p256dh).to_owned(),
        (&b.keys.auth).to_owned(),
    )
    .await?;
    let id=id.ok_or_else(||ApiError::conflict("This device is linked to another person. Turn alerts off in that account before enabling them here."))?;
    // Inactive endpoint takeover is explicit after client unsubscribe. Clear old queued
    // deliveries and set ownership atomically, never deliver old-user notifications.
    crate::repositories::push::subscribe_update_push_subscriptions(
        &tx,
        (id).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    crate::repositories::push::subscribe_update_push_deliveries(
        &tx,
        (id).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    super::audit_workspace(
        &tx,
        &p,
        "push.device_enabled",
        "push_subscription",
        id,
        json!({"enabled":true}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    pub endpoint: String,
}
pub async fn subscription_status(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Endpoint>,
) -> Result<Json<Value>> {
    let active: bool = crate::repositories::push::subscription_status_select_push_subscriptions(
        &s.db,
        (hash(&b.endpoint)).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    Ok(Json(json!({"active":active&&s.push_enabled()})))
}
pub async fn unsubscribe(
    State(s): State<AppState>,
    p: WorkspacePrincipal,
    Json(b): Json<Endpoint>,
) -> Result<Json<Value>> {
    let mut tx = s.db.begin().await?;
    crate::repositories::push::unsubscribe_update_push_subscriptions(
        &tx,
        (hash(&b.endpoint)).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    crate::repositories::push::unsubscribe_update_push_deliveries(
        &tx,
        (hash(&b.endpoint)).to_owned(),
        (p.id).to_owned(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

pub async fn run(s: AppState) {
    if s.push.is_none() {
        return;
    }
    loop {
        // Four independent leased jobs per cycle, with bounded parallel network calls.
        let results = tokio::join!(
            deliver_one(&s),
            deliver_one(&s),
            deliver_one(&s),
            deliver_one(&s)
        );
        for result in [results.0, results.1, results.2, results.3] {
            if let Err(error) = result {
                tracing::error!(status=?error.0,"push outbox cycle failed");
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
async fn deliver_one(s: &AppState) -> Result<()> {
    let Some(service) = &s.push else {
        return Ok(());
    };
    if !service.ready(){return Ok(());}
    let mut tx = s.db.begin().await?;
    let job: Option<Uuid> =
        crate::repositories::push::deliver_one_select_push_deliveries(&tx).await?;
    let Some(id) = job else {
        return Ok(());
    };
    let row = crate::repositories::push::deliver_one_select_push_deliveries_2(&tx, (id).to_owned())
        .await?;
    let now = chrono::Utc::now();
    let allowed: Option<chrono::DateTime<chrono::Utc>> = row.try_get("", "allowed_after")?;
    let expired = !row.try_get::<bool>("", "active")?
        || !row.try_get::<bool>("", "same_owner")?
        || !row.try_get::<bool>("", "active_user")?
        || row.try_get::<bool>("", "obsolete")?
        || row.try_get::<chrono::DateTime<chrono::Utc>>("", "expires_at")? <= now;
    if expired || allowed.is_none() {
        crate::repositories::push::deliver_one_update_push_deliveries(
            &tx,
            (id).to_owned(),
            (if expired { "expired" } else { "suppressed" }).to_owned(),
            (if expired {
                "expired_or_obsolete"
            } else {
                "preferences"
            })
            .to_owned(),
        )
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    if allowed.is_some_and(|at| at > now) {
        crate::repositories::push::deliver_one_update_push_deliveries_2(
            &tx,
            (id).to_owned(),
            (allowed).to_owned(),
        )
        .await?;
        tx.commit().await?;
        return Ok(());
    }
    let lease = Uuid::new_v4();
    crate::repositories::push::deliver_one_update_push_deliveries_3(
        &tx,
        (id).to_owned(),
        (lease).to_owned(),
    )
    .await?;
    tx.commit().await?;
    let payload: Value = row.try_get("", "payload_json")?;
    let notification: Uuid = row.try_get("", "notification_id")?;
    let safe_payload=notification_payload(&row.try_get::<String>("", "notification_type")?,&payload,row.try_get("", "workspace_id")?,notification).to_string();
    let info = SubscriptionInfo::new(
        row.try_get::<String>("", "endpoint")?,
        row.try_get::<String>("", "p256dh")?,
        row.try_get::<String>("", "auth")?,
    );
    let result = service.send(&info, safe_payload.as_bytes()).await;
    let (status, error) = match result {
        Ok(200..=299) => ("sent", None),
        Ok(404 | 410) => ("expired", Some("subscription_expired")),
        _ if row.try_get::<i32>("", "attempts")? + 1 >= 5 => ("failed", Some("delivery_failed")),
        _ => ("pending", Some("retry_scheduled")),
    };
    let mut tx = s.db.begin().await?;
    let changed = crate::repositories::push::deliver_one_update_push_deliveries_4(
        &tx,
        (id).to_owned(),
        (status).to_owned(),
        (error).to_owned(),
        (lease).to_owned(),
    )
    .await?
    .rows_affected();
    if status == "expired" && changed > 0 {
        crate::repositories::push::deliver_one_update_push_subscriptions(
            &tx,
            (row.try_get::<Uuid>("", "subscription_id")?).to_owned(),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Keep lock-screen text generic and route taps back to the owning workspace.
pub fn notification_payload(kind:&str, payload:&Value, workspace:Uuid, notification:Uuid)->Value {
    let request=payload["request_id"].as_str().and_then(|value|Uuid::parse_str(value).ok());
    let url=match request {Some(id)=>format!("/requests?id={id}&workspace={workspace}"),None=>format!("/requests?workspace={workspace}")};
    json!({"kind":kind,"url":url,"tag":format!("request-{notification}")})
}
